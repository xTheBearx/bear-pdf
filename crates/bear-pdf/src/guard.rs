//! Keeps a harmful file out of the window. Before a file is read here, a second copy of the
//! program reads all of it with a limit on memory and time. If that copy fails, the file is
//! refused. The limit is kept by the program's own allocator, the same on every system.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// The argument that makes the program the checking copy.
pub const CHECK: &str = "--check-file";
/// The most memory the checking copy may hold at once.
const MEMORY: usize = 2 << 30;
/// How long it may take, and how much longer for each megabyte of the file.
const TIME: Duration = Duration::from_secs(60);
const TIME_PER_MB: Duration = Duration::from_millis(500);
const REFUSED: &str = "Bear PDF did not open this file, to protect your computer: reading it \
                       takes too much memory or time, or breaks the reader.";

static HELD: AtomicUsize = AtomicUsize::new(0);
static LIMIT: AtomicUsize = AtomicUsize::new(usize::MAX);

/// The system's allocator, counting. Past the limit it ends the process: handing back nothing
/// would let a reader carry on with half a file and call it sound.
pub struct Counting;

fn take(size: usize) {
    let held = HELD.fetch_add(size, Relaxed).saturating_add(size);
    if held > LIMIT.load(Relaxed) {
        std::process::abort();
    }
}

// SAFETY: every call goes to the system's allocator with the arguments it came with; only the
// sizes are counted besides.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        take(layout.size());
        // SAFETY: the caller keeps `alloc`'s contract.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        take(layout.size());
        // SAFETY: the caller keeps `alloc_zeroed`'s contract.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Relaxed);
        // SAFETY: `ptr` came from the system's allocator with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        take(size.saturating_sub(layout.size()));
        HELD.fetch_sub(layout.size().saturating_sub(size), Relaxed);
        // SAFETY: the caller keeps `realloc`'s contract.
        unsafe { System.realloc(ptr, layout, size) }
    }
}

/// What the window sends: the password's length, the password, then the file.
fn request(bytes: &[u8], password: Option<&str>) -> Vec<u8> {
    let length = password.map_or(u32::MAX, |p| p.len() as u32);
    let mut out = length.to_le_bytes().to_vec();
    out.extend_from_slice(password.unwrap_or_default().as_bytes());
    out.extend_from_slice(bytes);
    out
}

fn parse(mut data: Vec<u8>) -> Option<(Vec<u8>, Option<String>)> {
    let length = u32::from_le_bytes(data.get(..4)?.try_into().ok()?);
    let used = if length == u32::MAX {
        0
    } else {
        length as usize
    };
    let end = used.checked_add(4)?;
    let password = String::from_utf8(data.get(4..end)?.to_vec()).ok()?;
    data.drain(..end);
    Some((data, (length != u32::MAX).then_some(password)))
}

/// The checking copy: reads the file from the window and ends with success if all went well.
pub fn check_here() -> ExitCode {
    LIMIT.store(HELD.load(Relaxed) + MEMORY, Relaxed);
    let mut data = Vec::new();
    if std::io::stdin().read_to_end(&mut data).is_err() {
        return ExitCode::FAILURE;
    }
    let Some((bytes, password)) = parse(data) else {
        return ExitCode::FAILURE;
    };
    match bear_pdf_core::inspect::inspect(bytes, password.as_deref()) {
        Ok(()) => ExitCode::SUCCESS,
        // The window reads an unreadable file again and says what is wrong with it.
        Err(bear_pdf_core::Error::Unreadable(_)) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// This program's file. Linux names it by the running process, so that an update which has
/// replaced the file does not stop the check.
fn program() -> std::io::Result<PathBuf> {
    if cfg!(target_os = "linux") {
        return Ok("/proc/self/exe".into());
    }
    std::env::current_exe()
}

fn finished(child: &mut Child, limit: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < limit {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => break,
        }
    }
    // It may have just ended by itself.
    let _ = child.kill();
    let _ = child.wait();
    false
}

fn run(mut command: Command, request: Vec<u8>, limit: Duration) -> bool {
    command.stdin(Stdio::piped()).stdout(Stdio::null());
    let Ok(mut child) = command.stderr(Stdio::null()).spawn() else {
        return false;
    };
    let Some(mut input) = child.stdin.take() else {
        return false;
    };
    // Written from a thread of its own, so that the time limit holds meanwhile.
    std::thread::spawn(move || input.write_all(&request));
    finished(&mut child, limit)
}

/// Whether the file is safe to read in the window. Waits, so call it from a job.
pub fn check(bytes: &[u8], password: Option<&str>) -> Result<(), String> {
    // Unit tests are not the program, so they have no checking copy to start.
    if cfg!(test) {
        return Ok(());
    }
    let program = program().map_err(|e| e.to_string())?;
    let mut command = Command::new(program);
    command.arg(CHECK);
    let megabytes = u32::try_from(bytes.len() >> 20).unwrap_or(u32::MAX);
    let limit = TIME.saturating_add(TIME_PER_MB.saturating_mul(megabytes));
    if run(command, request(bytes, password), limit) {
        Ok(())
    } else {
        Err(REFUSED.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_arrives_as_it_was_sent() {
        for password in [None, Some(""), Some("secret")] {
            let (bytes, got) = parse(request(b"%PDF", password)).unwrap();
            assert_eq!((bytes.as_slice(), got.as_deref()), (&b"%PDF"[..], password));
        }
        assert!(parse(vec![9, 0, 0, 0, 1]).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_check_that_fails_or_hangs_refuses_the_file() {
        let shell = |script: &str| {
            let mut command = Command::new("sh");
            command.args(["-c", script]);
            run(command, vec![0; 1 << 20], Duration::from_millis(500))
        };
        assert!(shell("cat >/dev/null"));
        assert!(!shell("exit 1"));
        assert!(!shell("kill -ABRT $$"));
        assert!(!shell("sleep 5"));
    }
}
