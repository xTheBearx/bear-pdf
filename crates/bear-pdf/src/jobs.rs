//! Runs slow work, file dialogs included, away from the window's thread.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use bear_pdf_core::Error;
use bear_pdf_core::batch::{self, Action};
use bear_pdf_core::compare::{self, Change};
use bear_pdf_core::edit::{self, Edit};
use bear_pdf_core::history::Bytes;
use bear_pdf_core::protect;
use bear_pdf_core::protect::Protection;
use bear_pdf_core::publish;
use bear_pdf_core::render::Source;
use bear_pdf_core::text;
use bear_pdf_core::textedit::{self, Run};
use bear_pdf_keys::{Places, Search, create};

use crate::doc::DocInfo;
use crate::find::Searched;
use crate::guard;
use crate::progress::{Running, Watch};
use crate::recovery;
use crate::tab::Revision;

const UNSAFE: &str = "That file was not added, to protect your computer: it takes too much \
                      memory or time to read, or breaks the reader.";

/// What a file chosen in a dialog is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick {
    Open,
    InsertFile(Revision, usize),
    Picture,
    Signature,
    Certificate,
    Compare(Revision),
    BatchFiles,
    Folder,
    /// Pictures to make a file from.
    Pictures,
}

/// The answer of a finished job.
pub enum Done {
    Read {
        path: PathBuf,
        result: Result<(Bytes, DocInfo), String>,
        recovered: bool,
        password: Option<Protection>,
    },
    /// The file opens only with a password; `wrong` says one was tried.
    Locked {
        path: PathBuf,
        from: Option<PathBuf>,
        wrong: bool,
    },
    Compared {
        tab: Revision,
        result: Result<Vec<Change>, String>,
    },
    /// The report of a batch, and the folder it wrote to.
    Batched(String, PathBuf),
    /// How many files were written, and in which folder.
    Written(Result<usize, String>, PathBuf),
    /// Long work was stopped by the person.
    Cancelled,
    /// The keys that can be signed with.
    Keys(Search),
    /// A new identity's file and password; nothing if the person chose no place for it.
    IdentityMade(Result<Option<(PathBuf, String)>, String>),
    Changed {
        tab: u64,
        base: Bytes,
        change: Edit,
        result: Result<(Vec<u8>, DocInfo), Error>,
    },
    Reread {
        tab: u64,
        bytes: Bytes,
        result: Result<DocInfo, String>,
    },
    Saved {
        tab: u64,
        path: PathBuf,
        bytes: Bytes,
        result: Result<(), String>,
    },
    Picked {
        what: Pick,
        paths: Vec<PathBuf>,
    },
    SaveAs {
        tab: u64,
        path: Option<PathBuf>,
    },
    /// The file written, or `None` if none was chosen.
    Exported(Result<Option<PathBuf>, String>),
    ExportTo {
        bytes: Bytes,
        password: Option<Protection>,
        pages: Vec<usize>,
        path: PathBuf,
    },
    Found {
        wanted: Searched,
        hits: Vec<(usize, bear_pdf_core::geometry::Rect)>,
    },
    RunFound {
        tab: Revision,
        page: usize,
        result: Result<Run, String>,
    },
    Printed(Result<(), String>),
}

pub struct Jobs {
    sender: Sender<Done>,
    receiver: Receiver<Done>,
    ctx: egui::Context,
}

impl Jobs {
    pub fn new(ctx: egui::Context) -> Self {
        let (sender, receiver) = channel();
        Self {
            sender,
            receiver,
            ctx,
        }
    }

    /// Runs `work` on its own thread and wakes the window when it is done.
    pub fn spawn(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let sender = self.sender.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            // The window may have closed while the work ran.
            let _ = sender.send(work());
            ctx.request_repaint();
        });
    }

    pub fn ctx(&self) -> egui::Context {
        self.ctx.clone()
    }

    pub fn take(&self) -> Vec<Done> {
        self.receiver.try_iter().collect()
    }

    /// Reads a file, or with `from` the recovered copy that belongs to `path`.
    pub fn read(&self, path: PathBuf, from: Option<PathBuf>) {
        self.read_with(path, from, None);
    }

    pub fn read_with(&self, path: PathBuf, from: Option<PathBuf>, password: Option<String>) {
        // Resolve ordinary paths before leaving the caller's directory.
        // A legacy recovery record has no known base directory.
        let resolved = if from.is_some() {
            Ok(path.clone())
        } else {
            std::path::absolute(&path)
        };
        self.spawn(move || match resolved {
            Ok(path) => read(path, from, password),
            Err(e) => Done::Read {
                path,
                result: Err(e.to_string()),
                recovered: false,
                password: None,
            },
        });
    }

    pub fn change(
        &self,
        tab: u64,
        path: PathBuf,
        base: Bytes,
        change: Edit,
        password: Option<Protection>,
        watch: Option<Watch>,
    ) {
        self.spawn(move || {
            let running = watch.map(Running);
            let step = |done, total| running.as_ref().is_none_or(|r| r.0.step(done, total));
            let result = vetted(&change).and_then(|()| edit::apply_watched(&base, &change, &step));
            let result = result.and_then(|out| {
                let info = DocInfo::read(&Arc::new(out.clone()))?;
                // A full disk must not lose the change that was just made.
                if let Err(e) = recovery::keep(&path, &out, password.as_ref()) {
                    eprintln!("bear-pdf: no recovery copy could be written: {e}");
                }
                Ok((out, info))
            });
            Done::Changed {
                tab,
                base,
                change,
                result,
            }
        });
    }

    /// Reads a version again after undo or redo.
    pub fn reread(&self, tab: u64, bytes: Bytes) {
        self.spawn(move || {
            let result = DocInfo::read(&bytes).map_err(|e| e.to_string());
            Done::Reread { tab, bytes, result }
        });
    }

    pub fn save(&self, tab: u64, path: PathBuf, bytes: Bytes, password: Option<Protection>) {
        self.spawn(move || {
            let result = write_protected(&path, &bytes, password.as_ref());
            Done::Saved {
                tab,
                path,
                bytes,
                result,
            }
        });
    }

    pub fn export(
        &self,
        bytes: Bytes,
        pages: Vec<usize>,
        path: PathBuf,
        password: Option<Protection>,
    ) {
        self.spawn(move || {
            let result = edit::extract(&bytes, &pages)
                .map_err(|e| e.to_string())
                .and_then(|out| write_protected(&path, &out, password.as_ref()));
            Done::Exported(result.map(|()| Some(path)))
        });
    }

    pub fn find(&self, source: Arc<Source>, wanted: Searched) {
        self.spawn(move || {
            let mut hits = Vec::new();
            for page in 0..source.page_count() {
                let lines = text::lines(text::letters(&source, page).unwrap_or_default());
                let found = text::search(&lines, &wanted.0, wanted.1);
                hits.extend(found.into_iter().map(|r| (page, r)));
            }
            Done::Found { wanted, hits }
        });
    }

    pub fn find_run(
        &self,
        tab: Revision,
        bytes: Bytes,
        source: Arc<Source>,
        at: (usize, bear_pdf_core::geometry::Point),
    ) {
        self.spawn(move || {
            let (page, point) = at;
            let result = textedit::run_at(&bytes, &source, page, point).map_err(|e| e.to_string());
            Done::RunFound { tab, page, result }
        });
    }

    pub fn pick(&self, what: Pick) {
        self.spawn(move || {
            let dialog = rfd::FileDialog::new();
            let paths = match what {
                Pick::Open => dialog.add_filter("PDF", &["pdf"]).pick_files(),
                Pick::InsertFile(..) => dialog
                    .add_filter("PDF", &["pdf"])
                    .pick_file()
                    .map(|p| vec![p]),
                Pick::Certificate => dialog
                    .add_filter("Certificates", &["p12", "pfx"])
                    .pick_file()
                    .map(|p| vec![p]),
                Pick::Compare(_) => dialog
                    .add_filter("PDF", &["pdf"])
                    .pick_file()
                    .map(|p| vec![p]),
                Pick::BatchFiles => dialog.add_filter("PDF", &["pdf"]).pick_files(),
                Pick::Folder => dialog.pick_folder().map(|p| vec![p]),
                Pick::Pictures => dialog
                    .add_filter("Pictures", &["png", "jpg", "jpeg"])
                    .pick_files(),
                Pick::Picture | Pick::Signature => dialog
                    .add_filter("Pictures", &["png", "jpg", "jpeg"])
                    .pick_file()
                    .map(|p| vec![p]),
            };
            Done::Picked {
                what,
                paths: paths.unwrap_or_default(),
            }
        });
    }

    /// Looks for keys, which can take a while: cards are read and programs are asked.
    pub fn find_keys(&self, places: Places) {
        self.spawn(move || Done::Keys(bear_pdf_keys::search(&places)));
    }

    /// Asks where to keep a new identity and writes it there.
    pub fn make_identity(&self, name: String, email: String, password: String) {
        self.spawn(move || {
            let chosen = rfd::FileDialog::new()
                .add_filter("Certificates", &["p12"])
                .set_file_name("signing-identity.p12")
                .save_file();
            Done::IdentityMade(match chosen {
                Some(path) => create::identity(&path, &name, &email, &password)
                    .map(|()| Some((path, password))),
                None => Ok(None),
            })
        });
    }

    /// Finds what changed from the file at `other` to the open version.
    pub fn compare(&self, tab: Revision, other: PathBuf, current: Bytes, watch: Watch) {
        self.spawn(move || {
            let running = Running(watch);
            let result = read_checked(&other).and_then(|old| {
                let step = |done, total| running.0.step(done, total);
                compare::compare(&Arc::new(old), &current, &step).map_err(|e| e.to_string())
            });
            if running.0.cancelled() {
                return Done::Cancelled;
            }
            Done::Compared { tab, result }
        });
    }

    /// Does `action` to each file, or joins them without one, writing into `folder`.
    pub fn batch(
        &self,
        files: Vec<PathBuf>,
        folder: PathBuf,
        action: Option<Action>,
        watch: Watch,
    ) {
        self.spawn(move || {
            let running = Running(watch);
            let report = match action {
                Some(action) => each(&files, &folder, &action, &running.0),
                None => joined(&files, &folder, &running.0),
            };
            Done::Batched(report, folder)
        });
    }

    /// Asks where the flattened copy goes and writes it there.
    pub fn pick_flat(&self, bytes: Bytes, password: Option<Protection>, suggestion: String) {
        self.spawn(move || {
            Done::Exported(save_dialog(&suggestion).map_or(Ok(None), |path| {
                let flat = publish::flatten(&bytes).map_err(|e| e.to_string())?;
                write_protected(&path, &flat, password.as_ref()).map(|()| Some(path))
            }))
        });
    }

    pub fn pick_csv(&self, list: String, suggestion: String) {
        self.spawn(move || {
            let dialog = rfd::FileDialog::new().add_filter("CSV", &["csv"]);
            let chosen = dialog.set_file_name(&suggestion).save_file();
            Done::Exported(chosen.map_or(Ok(None), |path| {
                let written = write_safely(&path, list.as_bytes()).map_err(|e| e.to_string());
                written.map(|()| Some(path))
            }))
        });
    }

    pub fn pick_save(&self, tab: u64, suggestion: String) {
        self.spawn(move || Done::SaveAs {
            tab,
            path: save_dialog(&suggestion),
        });
    }

    pub fn pick_export(
        &self,
        bytes: Bytes,
        pages: Vec<usize>,
        password: Option<Protection>,
        suggestion: String,
    ) {
        self.spawn(move || match save_dialog(&suggestion) {
            Some(path) => Done::ExportTo {
                bytes,
                pages,
                path,
                password,
            },
            None => Done::Exported(Ok(None)),
        });
    }
}

/// Refuses a change that would bring in a harmful file.
fn vetted(change: &Edit) -> Result<(), Error> {
    match change {
        Edit::Insert { data, .. } => guard::check(data, None).map_err(|_| Error::Refused(UNSAFE)),
        _ => Ok(()),
    }
}

/// The bytes of a file that is safe to read.
fn read_checked(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    guard::check(&data, None)?;
    Ok(data)
}

fn read(path: PathBuf, from: Option<PathBuf>, password: Option<String>) -> Done {
    let recovered = from.is_some();
    let data = std::fs::read(from.as_ref().unwrap_or(&path)).map(Arc::new);
    // Before anything here looks inside the file.
    if let Ok(data) = &data
        && let Err(refused) = guard::check(data, password.as_deref())
    {
        return Done::Read {
            path,
            result: Err(refused),
            recovered,
            password: None,
        };
    }
    let mut protection = None;
    let data = match (data, &password) {
        (Ok(data), None) if protect::needs_password(&data) => {
            return Done::Locked {
                path,
                from,
                wrong: false,
            };
        }
        (Ok(data), Some(password)) => match protect::unlock(&data, password) {
            Ok(open) => {
                protection = Some(protect::opened(&data, password));
                Ok(Arc::new(open))
            }
            Err(_) => {
                return Done::Locked {
                    path,
                    from,
                    wrong: true,
                };
            }
        },
        (data, _) => data.map_err(|e| e.to_string()),
    };
    let result = data.and_then(|bytes| {
        let info = DocInfo::read(&bytes).map_err(|e| e.to_string())?;
        Ok((bytes, info))
    });
    Done::Read {
        path,
        result,
        recovered,
        password: protection,
    }
}

pub(crate) fn write_protected(
    path: &std::path::Path,
    bytes: &[u8],
    password: Option<&Protection>,
) -> Result<(), String> {
    let written = match password {
        Some(password) => {
            let locked = protect::protect(bytes, password).map_err(|e| e.to_string())?;
            write_safely(path, &locked)
        }
        None => write_safely(path, bytes),
    };
    written.map_err(|e| e.to_string())
}

/// A path in `folder` that no file has yet, so that nothing is written over.
pub(crate) fn unused(folder: &std::path::Path, stem: &str, suffix: &str) -> PathBuf {
    unused_as(folder, stem, suffix, "pdf")
}

/// As [`unused`], for a file of another kind.
pub(crate) fn unused_as(folder: &std::path::Path, stem: &str, suffix: &str, kind: &str) -> PathBuf {
    let mut path = folder.join(format!("{stem}-{suffix}.{kind}"));
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = folder.join(format!("{stem}-{suffix}-{n}.{kind}"));
    }
    path
}

fn each(files: &[PathBuf], folder: &std::path::Path, action: &Action, watch: &Watch) -> String {
    let mut report = Vec::new();
    for (done, file) in files.iter().enumerate() {
        if !watch.step(done, files.len()) {
            let left = files.len() - done;
            report.push(format!(
                "Cancelled: {left} not done. Those above are written."
            ));
            break;
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let stem = file.file_stem().unwrap_or_default().to_string_lossy();
        let target = unused(folder, &stem, action.suffix());
        let outcome = read_checked(file)
            .and_then(|data| {
                // Within a file only the person's Cancel matters: the count is of files.
                let step = |_, _| !watch.cancelled();
                batch::run(data, action, &step).map_err(|e| e.to_string())
            })
            .and_then(|out| write_safely(&target, &out).map_err(|e| e.to_string()));
        report.push(match outcome {
            Ok(()) => format!("✓ {name}"),
            Err(e) => format!("× {name}: {e}"),
        });
    }
    report.join("\n")
}

fn joined(files: &[PathBuf], folder: &std::path::Path, watch: &Watch) -> String {
    let target = unused(folder, "files", "joined");
    let outcome = files
        .iter()
        .enumerate()
        .map(|(done, file)| match watch.step(done, files.len()) {
            true => read_checked(file),
            false => Err("cancelled".to_string()),
        })
        .collect::<Result<Vec<_>, _>>()
        .and_then(|data| batch::join(data).map_err(|e| e.to_string()))
        .and_then(|out| write_safely(&target, &out).map_err(|e| e.to_string()));
    match outcome {
        Ok(()) => format!("✓ Joined into {}", target.display()),
        Err(e) => format!("× Not joined: {e}"),
    }
}

fn save_dialog(suggestion: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("PDF", &["pdf"])
        .set_file_name(suggestion)
        .save_file()
}

/// Writes beside the target first, so that a failure leaves the old file whole.
pub fn write_safely(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::{ErrorKind, Write};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (temporary, mut file) = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!(".bear-{}-{n}.part", std::process::id());
        let candidate = path.with_file_name(name);
        match std::fs::File::create_new(&candidate) {
            Ok(file) => break (candidate, file),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let written = (|| {
        file.write_all(bytes)?;
        if let Ok(old) = std::fs::metadata(path) {
            file.set_permissions(old.permissions())?;
        }
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)
    })();
    if written.is_err() {
        // Nothing to do if even the cleanup fails.
        let _ = std::fs::remove_file(&temporary);
    }
    written
}
