//! One deadline and a live Rust allocation budget for the serial PDF worker.

#[cfg(any(test, target_os = "android", target_os = "ios"))]
mod memory;

use std::cell::Cell;
use std::time::{Duration, Instant};

const MEMORY: usize = 256 << 20;
const DEADLINE: Duration = Duration::from_secs(12);
const MAX_REPLY: usize = 16 << 20;

#[derive(Clone, Copy)]
struct Limits {
    until: Instant,
    memory: usize,
}

thread_local! {
    static ACTIVE: Cell<Option<Limits>> = const { Cell::new(None) };
}

pub(super) fn run<T>(work: impl FnOnce() -> T) -> T {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    memory::begin();
    limited(MEMORY, DEADLINE, work)
}

pub(crate) fn limited<T>(ram: usize, t: Duration, f: impl FnOnce() -> T) -> T {
    struct Reset(Option<Limits>);
    impl Drop for Reset {
        fn drop(&mut self) {
            ACTIVE.set(self.0);
        }
    }
    let until = Instant::now() + t;
    let _reset = Reset(ACTIVE.replace(Some(Limits { until, memory: ram })));
    f()
}

/// A decoder may call this from a thread without the caller's local state.
pub(crate) fn cancellation() -> impl Fn() -> bool + Send + Sync + 'static {
    let active = ACTIVE.get();
    move || {
        active.is_some_and(|limits| {
            let expired = Instant::now() >= limits.until;
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let expired = expired || memory::usage().1 > limits.memory;
            expired
        })
    }
}

pub(crate) fn checkpoint() -> Result<(), String> {
    reserve(0)
}

/// Check headroom before a large operation. The native allocator also counts
/// allocations inside third-party parsers and on their helper threads.
pub(crate) fn reserve(extra: usize) -> Result<(), String> {
    let Some(limits) = ACTIVE.get() else {
        return Ok(());
    };
    if Instant::now() >= limits.until {
        return Err("PDF processing took too long. Try a simpler file.".into());
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    let (live, peak) = memory::usage();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let (live, peak) = (0, 0);
    if peak > limits.memory || extra > limits.memory.saturating_sub(live) {
        return Err("This PDF needs too much memory for mobile.".into());
    }
    Ok(())
}

// Stop at the wire limit, including any JSON escaping, before crossing FFI.
pub(super) fn encode(reply: &serde_json::Value) -> String {
    encode_with_limit(reply, MAX_REPLY)
}

fn encode_with_limit(reply: &serde_json::Value, limit: usize) -> String {
    use std::io::Write;
    struct Buffer(Vec<u8>, usize);
    impl Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            if bytes.len() > self.1 - self.0.len() {
                return Err(std::io::Error::other("Response too large"));
            }
            self.0.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    const LARGE: &str = r#"{"ok":false,"error":"The reply is too large."}"#;
    let mut buf = Buffer(Vec::new(), limit);
    serde_json::to_writer(&mut buf, reply)
        .ok()
        .and_then(|_| String::from_utf8(buf.0).ok())
        .unwrap_or_else(|| LARGE.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn headroom_and_deadlines_reset_after_each_command() {
        run(|| {
            limited(8, DEADLINE, || {
                assert!(reserve(8).is_ok());
                assert!(reserve(9).is_err());
            });
            limited(MEMORY, Duration::ZERO, || assert!(checkpoint().is_err()));
            assert!(reserve(9).is_ok());
        });
        assert!(ACTIVE.get().is_none());
    }

    #[test]
    fn codec_helpers_observe_the_callers_deadline_across_threads() {
        let expired = limited(MEMORY, Duration::ZERO, cancellation);
        assert!(std::thread::spawn(expired).join().unwrap());
        let active = limited(MEMORY, DEADLINE, cancellation);
        assert!(!std::thread::spawn(active).join().unwrap());
    }

    #[test]
    fn json_escaping_is_part_of_the_response_limit() {
        let reply = json!({"ok":true,"text":"\n\""});
        let size = reply.to_string().len();
        assert_eq!(encode_with_limit(&reply, size), reply.to_string());
        let denied = encode_with_limit(&reply, size - 1);
        assert!(denied.contains(r#""ok":false"#));
    }
}
