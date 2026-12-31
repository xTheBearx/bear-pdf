//! How this copy was installed, and the same way to update it.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use super::{Result, Version};

const PACKAGED: &str = "/usr/bin/bear-pdf";

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    /// The Windows setup program.
    Setup,
    Deb,
    Rpm,
    /// The program that `install.sh` copied to this place.
    Local(PathBuf),
    /// The Mac app.
    Image,
}

/// What to start when this program has closed.
#[derive(Clone, PartialEq, Debug)]
pub struct Successor {
    program: PathBuf,
    args: &'static [&'static str],
}

#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    /// It is installed, and the new program can take over.
    Restart(Successor),
    /// It can be installed only after this program has closed.
    Close(Successor),
    /// The person drags the app from the open disk image.
    Drag,
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn on_path(name: &str) -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).any(|folder| folder.join(name).is_file())
}

fn answers(program: &str, args: &[&str]) -> bool {
    let mut command = Command::new(program);
    let command = command.args(args).stdin(Stdio::null());
    command.output().is_ok_and(|out| out.status.success())
}

/// Linux says so if the program was replaced since it started.
fn this_program() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let old = exe.to_str().and_then(|exe| exe.strip_suffix(" (deleted)"));
    Some(old.map_or(exe.clone(), PathBuf::from))
}

fn on_windows(exe: &Path) -> Option<Kind> {
    let programs = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    let installed = programs.join("Programs/Bear PDF/bear-pdf.exe");
    same_file(exe, &installed).then_some(Kind::Setup)
}

fn on_mac(exe: &Path) -> Option<Kind> {
    exe.parent()?
        .ends_with("Contents/MacOS")
        .then_some(Kind::Image)
}

fn on_linux(exe: &Path) -> Option<Kind> {
    if exe == Path::new(PACKAGED) {
        // Changing the system needs an administrator's password.
        if !on_path("pkexec") {
            return None;
        }
        if on_path("apt-get") && answers("dpkg-query", &["-S", PACKAGED]) {
            return Some(Kind::Deb);
        }
        let rpm = on_path("dnf") && answers("rpm", &["-qf", PACKAGED]);
        return rpm.then_some(Kind::Rpm);
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let local = home.join(".local/bin/bear-pdf");
    same_file(exe, &local).then_some(Kind::Local(local))
}

impl Kind {
    /// None for a portable copy or one that someone built.
    pub fn find() -> Option<Self> {
        let exe = this_program()?;
        if cfg!(windows) {
            on_windows(&exe)
        } else if cfg!(target_os = "macos") {
            on_mac(&exe)
        } else {
            on_linux(&exe)
        }
    }

    /// The name of its file in a release.
    pub fn file_name(&self, version: Version) -> String {
        let processor = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        };
        let end = match self {
            Self::Setup => format!("windows-{processor}-setup.exe"),
            Self::Deb => format!("linux-{processor}.deb"),
            Self::Rpm => format!("linux-{processor}.rpm"),
            Self::Local(_) => format!("linux-{processor}.tar.gz"),
            Self::Image => "macos.dmg".into(),
        };
        format!("bear-pdf-{version}-{end}")
    }

    /// `file` was checked against the release before.
    pub fn install(self, version: Version, file: &Path) -> Result<Step> {
        let restart = |program: PathBuf| Ok(Step::Restart(Successor { program, args: &[] }));
        let folder = file.parent().ok_or("The update has no folder.")?;
        match self {
            Self::Setup => Ok(Step::Close(Successor {
                program: file.into(),
                args: &["/S", "/UPDATE"],
            })),
            Self::Deb => {
                as_administrator("apt-get", file, folder)?;
                restart(PACKAGED.into())
            }
            Self::Rpm => {
                as_administrator("dnf", file, folder)?;
                restart(PACKAGED.into())
            }
            Self::Local(program) => {
                replace(version, file, &program)?;
                restart(program)
            }
            Self::Image => {
                if !run("open", &[file.as_ref()], folder)?.is_empty() {
                    return Err("Could not open the disk image.".into());
                }
                Ok(Step::Drag)
            }
        }
    }
}

/// Returns why it failed, or nothing. What it says goes to a file, so that it can finish
/// even if this program is closed meanwhile.
fn run(program: &str, args: &[&OsStr], folder: &Path) -> Result<String> {
    let log = folder.join("log");
    let unsaved = |_| "Could not save the log.".to_string();
    let output = fs::File::create(&log).map_err(unsaved)?;
    let errors = output.try_clone().map_err(unsaved)?;
    let status = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .status()
        .map_err(|_| format!("Could not start {program}."))?;
    if status.success() {
        return Ok(String::new());
    }
    // pkexec says so when nobody allowed it.
    if program == "pkexec" && matches!(status.code(), Some(126 | 127)) {
        return Ok("It needs an administrator's password.".into());
    }
    let text = fs::read(&log).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let line = text.lines().rev().find(|line| !line.trim().is_empty());
    let line = line.unwrap_or("It gave no reason.");
    Ok(line.chars().filter(|c| !c.is_control()).take(200).collect())
}

fn as_administrator(manager: &str, file: &Path, folder: &Path) -> Result<()> {
    let args: [&OsStr; 4] = [
        manager.as_ref(),
        "install".as_ref(),
        "-y".as_ref(),
        file.as_ref(),
    ];
    let failed = run("pkexec", &args, folder)?;
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("The update was not installed. {failed}"))
    }
}

/// Swaps the program in one step, so that there is always a whole one.
fn replace(version: Version, archive: &Path, program: &Path) -> Result<()> {
    let folder = archive.parent().ok_or("The update has no folder.")?;
    let name = Kind::Local(program.into()).file_name(version);
    let inside = format!("{}/bear-pdf", name.trim_end_matches(".tar.gz"));
    let args: [&OsStr; 5] = [
        "-xzf".as_ref(),
        archive.as_ref(),
        "-C".as_ref(),
        folder.as_ref(),
        inside.as_ref(),
    ];
    let failed = run("tar", &args, folder)?;
    if !failed.is_empty() {
        return Err(format!("Could not unpack the update. {failed}"));
    }
    let new = program.with_file_name(".bear-pdf-update");
    let swap = || {
        // The two folders can be on different disks.
        fs::copy(folder.join(&inside), &new)?;
        fs::File::open(&new)?.sync_all()?;
        fs::rename(&new, program)
    };
    swap().map_err(|_| {
        let _ = fs::remove_file(&new);
        "Could not replace the program.".to_string()
    })
}

static SUCCESSOR: Mutex<Option<Successor>> = Mutex::new(None);

/// Remembers what to start after the window has closed, or forgets it.
pub fn succeed(next: Option<Successor>) {
    if let Ok(mut held) = SUCCESSOR.lock() {
        *held = next;
    }
}

impl Successor {
    fn start(&self) -> std::io::Error {
        let mut command = Command::new(&self.program);
        command.args(self.args);
        #[cfg(unix)]
        return std::os::unix::process::CommandExt::exec(&mut command);
        // The setup waits until this program is gone.
        #[cfg(not(unix))]
        match command.spawn() {
            Ok(_) => std::process::exit(0),
            Err(error) => error,
        }
    }
}

/// The last thing before the program ends.
pub fn start_successor() {
    let next = SUCCESSOR.lock().ok().and_then(|mut held| held.take());
    if let Some(error) = next.map(|next| next.start()) {
        crate::diagnostics::record("update", &error.kind().to_string());
        rfd::MessageDialog::new()
            .set_title("Bear PDF")
            .set_description("Could not start the update. Open Bear PDF again.")
            .show();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_that_was_not_installed_is_left_alone() {
        // The tests run from the build folder.
        assert_eq!(Kind::find(), None);
        assert_eq!(on_mac(Path::new("/tmp/bear-pdf")), None);
        let app = "/Applications/Bear PDF.app/Contents/MacOS/bear-pdf";
        assert_eq!(on_mac(Path::new(app)), Some(Kind::Image));
    }

    #[test]
    fn the_setup_runs_only_after_closing() {
        let version = Version::current();
        let step = Kind::Setup.install(version, Path::new("folder/s.exe"));
        let Ok(Step::Close(next)) = step else {
            panic!("it must wait");
        };
        assert_eq!(next.args, ["/S", "/UPDATE"]);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_archive_replaces_the_program_or_changes_nothing() {
        let tmp = std::env::temp_dir().join(format!("bear-pdf-update-{}", std::process::id()));
        let program = tmp.join("bin/bear-pdf");
        fs::create_dir_all(tmp.join("bin")).unwrap();
        fs::write(&program, "old").unwrap();
        let version = Version::current();
        let kind = Kind::Local(program.clone());
        let name = kind.file_name(version);
        let archive = tmp.join(&name);
        fs::write(&archive, "damaged").unwrap();
        assert!(kind.clone().install(version, &archive).is_err());
        assert_eq!(fs::read(&program).unwrap(), b"old");

        let folder = name.trim_end_matches(".tar.gz");
        fs::create_dir_all(tmp.join("source").join(folder)).unwrap();
        fs::write(tmp.join("source").join(folder).join("bear-pdf"), "new").unwrap();
        let mut tar = Command::new("tar");
        tar.arg("-C").arg(tmp.join("source")).arg("-czf");
        assert!(tar.arg(&archive).arg(folder).status().unwrap().success());
        let step = kind.install(version, &archive).unwrap();
        assert!(matches!(step, Step::Restart(_)));
        assert_eq!(fs::read(&program).unwrap(), b"new");
        assert_eq!(fs::read_dir(tmp.join("bin")).unwrap().count(), 1);
        fs::remove_dir_all(tmp).unwrap();
    }
}
