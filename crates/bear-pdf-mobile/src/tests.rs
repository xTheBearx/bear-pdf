//! Exercises the native host contract with real PDF files and recovery folders.

#[path = "../../bear-pdf-core/tests/common/mod.rs"]
pub(super) mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};

use super::{App, Reply, session::MAX_BYTES};
use common::file;

const START: &str = r#"{"op":"start"}"#;
const OPEN: &str = r#"{"op":"open","name":"First.pdf"}"#;
const SAVE: &str = r#"{"op":"save"}"#;
const ROTATE: &str = r#"{"op":"rotate","turns":1}"#;
const STATE: &str = r#"{"op":"state"}"#;

/// Every test has a fresh host folder, even when Cargo runs in parallel.
struct Host {
    folder: PathBuf,
    app: App,
}

impl Host {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("bear-mobile-test-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        let mut app = App::default();
        assert_eq!(app.command(START, &folder).unwrap()["draft"], false);
        Self { folder, app }
    }

    fn opened() -> Self {
        let mut host = Self::new();
        fs::write(host.input(), file(&["First", "Second"]).as_slice()).unwrap();
        host.app.command(OPEN, &host.input()).unwrap();
        host
    }

    fn input(&self) -> PathBuf {
        self.folder.join("picked.pdf")
    }

    fn draft(&self) -> PathBuf {
        self.folder.join("recovery.pdf")
    }

    fn send(&mut self, req: &str) -> Reply {
        self.app.command(req, Path::new(""))
    }

    fn restart(&mut self) -> Value {
        self.app = App::default();
        self.app.command(START, &self.folder).unwrap()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.folder).unwrap();
    }
}

#[test]
fn open_and_save_use_only_the_separate_native_path() {
    let mut host = Host::new();
    let path = host.input();
    let save = host.folder.join("Other.pdf");
    fs::write(&path, file(&["First"]).as_slice()).unwrap();
    let req = json!({"op":"open","path":path,"name":"First.pdf"});
    assert!(host.send(&req.to_string()).is_err());
    host.app.command(OPEN, &path).unwrap();
    assert!(
        host.send(&json!({"op":"save","path":save}).to_string())
            .is_err()
    );
    assert!(!save.exists());
    assert!(host.app.command(START, Path::new(".")).is_err());
    let other = Host::new();
    assert!(host.app.command(START, &other.folder).is_err());
    host.send(ROTATE).unwrap();
    assert!(host.draft().exists());
    assert!(!other.draft().exists());
}

#[test]
fn failed_open_keeps_the_old_file_and_page() {
    let mut host = Host::opened();
    host.send(r#"{"op":"go","page":1}"#).unwrap();
    let path = host.folder.join("Other.pdf");
    let other = r#"{"op":"open","name":"Other.pdf"}"#;
    assert!(host.app.command(other, &path).is_err());
    fs::write(&path, b"This is not a PDF").unwrap();
    assert!(host.app.command(other, &path).is_err());
    let f = fs::File::create(&path).unwrap();
    f.set_len(MAX_BYTES as u64 + 1).unwrap();
    let error = host.app.command(other, &path).unwrap_err();
    assert!(error.contains("32 MiB"));
    let state = host.send(STATE).unwrap();
    assert_eq!(state["page"], 1);
    assert_eq!(state["name"], "First.pdf");
    assert_eq!(state["dirty"], false);
    assert_eq!(
        fs::read(host.input()).unwrap(),
        host.app.session.bytes().unwrap()
    );
}

#[test]
fn provider_cancellation_and_failed_exports_keep_dirty_work() {
    let mut host = Host::opened();
    let original = fs::read(host.input()).unwrap();
    host.send(ROTATE).unwrap();
    // An occupied path must never be overwritten or acknowledged as a save.
    assert!(host.app.command(SAVE, &host.input()).is_err());
    assert!(host.send(r#"{"op":"saved"}"#).is_err());
    let copy = host.folder.join("Cancelled.pdf");
    host.app.command(SAVE, &copy).unwrap();
    fs::remove_file(&copy).unwrap();
    // A cancelled picker sends no acknowledgement.
    assert!(host.send(r#"{"op":"close"}"#).is_err());
    assert!(host.app.command(OPEN, &host.input()).is_err());
    assert!(host.send(r#"{"op":"discard","confirmed":true}"#).is_err());
    assert_eq!(host.send(STATE).unwrap()["dirty"], true);
    assert_eq!(fs::read(host.input()).unwrap(), original);
    assert!(host.draft().exists());
    host.send(r#"{"op":"close","discard":true}"#).unwrap();
    assert!(!host.draft().exists());
    assert!(host.send(STATE).is_err());
}

#[test]
fn export_writes_the_edited_file_and_waits_for_provider_success() {
    let mut host = Host::opened();
    let original = fs::read(host.input()).unwrap();
    host.send(ROTATE).unwrap();
    let edited = fs::read(host.draft()).unwrap();
    let copy = host.folder.join("New.pdf");
    host.app.command(SAVE, &copy).unwrap();
    assert_ne!(edited, original);
    assert_eq!(fs::read(&copy).unwrap(), edited);
    assert!(host.draft().exists());
    assert_eq!(host.send(STATE).unwrap()["dirty"], true);
    let saved = host.send(r#"{"op":"saved"}"#).unwrap();
    assert_eq!(saved["dirty"], false);
    assert!(!host.draft().exists());
    assert_eq!(fs::read(host.input()).unwrap(), original);
    host.send(r#"{"op":"close"}"#).unwrap();
    assert_eq!(host.restart()["draft"], false);
}

#[test]
fn recovery_survives_restart_and_discard_needs_confirmation() {
    let mut host = Host::opened();
    host.send(ROTATE).unwrap();
    let changed = host.app.session.bytes().unwrap().to_vec();
    assert_eq!(host.restart()["draft"], true);
    assert!(host.app.command(OPEN, &host.input()).is_err());
    let recovered = host.send(r#"{"op":"recover"}"#).unwrap();
    assert_eq!(recovered["dirty"], true);
    assert_eq!(host.app.session.bytes().unwrap(), changed);
    assert!(host.send(r#"{"op":"close"}"#).is_err());
    assert_eq!(host.restart()["draft"], true);
    assert!(host.send(r#"{"op":"discard"}"#).is_err());
    assert_eq!(fs::read(host.draft()).unwrap(), changed);
    host.send(r#"{"op":"discard","confirmed":true}"#).unwrap();
    assert_eq!(host.restart()["draft"], false);
}

#[test]
fn recovery_failure_reports_unsaved_work_without_replacing_it() {
    let mut host = Host::opened();
    let partial = host.draft().with_extension("partial");
    fs::create_dir(partial).unwrap();
    let changed = host.send(ROTATE).unwrap();
    assert!(changed["warning"].is_string());
    assert_eq!(host.send(STATE).unwrap()["dirty"], true);
    assert!(host.send(r#"{"op":"close"}"#).is_err());
    assert!(!host.draft().exists());
}

#[test]
fn request_identifier_is_independent_from_the_form_field() {
    let mut host = Host::opened();
    let fields = host.send(r#"{"op":"forms"}"#).unwrap();
    let field = &fields["fields"][0]["id"];
    let req = json!({"op":"fill","id":37,"field":field,"value":"Jane"});
    let state = host.send(&req.to_string()).unwrap();
    assert_eq!(state["dirty"], true);
    let invalid = json!({"op":"fill","id":field,"value":"Other"});
    assert!(host.send(&invalid.to_string()).is_err());
    let fields = host.send(r#"{"op":"forms"}"#).unwrap();
    assert_eq!(fields["fields"][0]["value"], "Jane");
    assert!(host.draft().exists());
    host.send(r#"{"op":"undo"}"#).unwrap();
    assert!(!host.draft().exists());
}

#[test]
fn invalid_commands_are_rejected_without_modifying_a_document() {
    let mut host = Host::opened();
    let prior = host.send(STATE).unwrap();
    for req in ["", "{", "null", "[]", "7", r#"{"op":"recovered"}"#] {
        assert!(host.send(req).is_err());
    }
    let oversized = json!({"op":"rotate","turns":1,"pad":" ".repeat(262144)});
    assert!(host.send(&oversized.to_string()).is_err());
    assert_eq!(host.send(STATE).unwrap(), prior);
    assert!(!host.draft().exists());
}

fn bridge_reply(message: &str, path: &Path) -> Value {
    use super::bridge::bear_dispatch;
    use std::ffi::{CStr, CString};

    let request = CString::new(message).unwrap();
    let path = CString::new(path.to_str().unwrap()).unwrap();
    // SAFETY: both C strings outlive the synchronous call.
    let reply = unsafe { bear_dispatch(request.as_ptr(), path.as_ptr()) };
    assert!(!reply.is_null());
    // SAFETY: the reply belongs to this call and is released exactly once.
    let bytes = unsafe {
        let owned = CStr::from_ptr(reply).to_bytes().to_vec();
        super::bridge::bear_free(reply);
        owned
    };
    serde_json::from_slice(&bytes).unwrap()
}

#[test]
fn c_bridge_returns_owned_json_and_handles_missing_inputs() {
    let host = Host::opened();
    let empty = Path::new("");
    assert_eq!(bridge_reply(START, &host.folder)["ok"], true);
    assert_eq!(bridge_reply(OPEN, &host.input())["pages"], 2);
    assert_eq!(bridge_reply("{", empty)["ok"], false);
    assert_eq!(bridge_reply(STATE, empty)["name"], "First.pdf");
    assert_eq!(bridge_reply(r#"{"op":"close"}"#, empty)["ok"], true);
    // SAFETY: the interface handles null inputs and null releases.
    unsafe {
        let null = std::ptr::null();
        assert!(super::bridge::bear_dispatch(null, null).is_null());
        super::bridge::bear_free(std::ptr::null_mut());
    }
}

#[test]
fn incomplete_recovery_never_replaces_an_existing_draft() {
    let mut host = Host::opened();
    host.send(ROTATE).unwrap();
    let old = fs::read(host.draft()).unwrap();
    let stage = host.draft().with_extension("partial");
    fs::write(&stage, b"interrupted").unwrap();
    assert_eq!(host.restart()["draft"], true);
    assert!(!stage.exists());
    assert_eq!(fs::read(host.draft()).unwrap(), old);
    fs::write(&stage, b"interrupted").unwrap();
    host.send(r#"{"op":"discard","confirmed":true}"#).unwrap();
    assert!(!stage.exists());
    assert!(!host.draft().exists());
}

const RECOVER: &str = r#"{"op":"recover"}"#;
const DISPLAYED: &str = r#"{"op":"displayed"}"#;
const COPY_DRAFT: &str = r#"{"op":"save","draft":true}"#;

#[test]
fn interrupted_recovery_can_only_be_copied_or_explicitly_discarded() {
    let mut host = Host::opened();
    host.send(ROTATE).unwrap();
    let path = host.folder.join("Unverified.pdf");
    let original = fs::read(host.draft()).unwrap();
    assert_eq!(host.restart()["draftBlocked"], false);
    assert!(host.app.command(COPY_DRAFT, &path).is_err());
    host.send(RECOVER).unwrap();
    assert!(host.send(DISPLAYED).is_err());
    host.send(r#"{"op":"render","preview":true,"page":0,"width":120}"#)
        .unwrap();
    let area = json!({
        "op":"render", "page":0, "width":240,
        "region":{"x":0.1, "y":0.1, "w":0.25, "h":0.25}
    });
    assert!(host.send(&area.to_string()).unwrap()["confirmDisplay"].is_null());
    assert!(host.send(DISPLAYED).is_err());
    assert_eq!(host.restart()["draftBlocked"], true);
    assert!(host.send(RECOVER).is_err());
    assert!(host.send(DISPLAYED).is_err());
    assert!(host.send(r#"{"op":"discard"}"#).is_err());
    assert!(host.send(SAVE).is_err());
    host.app.command(COPY_DRAFT, &path).unwrap();
    assert_eq!(host.send(r#"{"op":"saved"}"#).unwrap()["copied"], true);
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::read(host.draft()).unwrap(), original);
    assert_eq!(host.restart()["draftBlocked"], true);
    host.send(r#"{"op":"discard","confirmed":true}"#).unwrap();
    assert_eq!(host.restart()["draft"], false);
    assert!(!host.draft().with_extension("attempt").exists());
}

#[test]
fn a_failed_parse_does_not_loop_or_overwrite_the_draft() {
    let mut host = Host::new();
    fs::write(host.draft(), b"Unfinished file").unwrap();
    assert_eq!(host.restart()["draftBlocked"], false);
    assert!(host.send(RECOVER).is_err());
    assert_eq!(host.restart()["draftBlocked"], true);
    assert!(host.send(RECOVER).is_err());
    assert_eq!(fs::read(host.draft()).unwrap(), b"Unfinished file");
    assert!(host.app.command(OPEN, &host.input()).is_err());
}

#[test]
fn only_a_confirmed_full_page_releases_the_recovery_marker() {
    let mut host = Host::opened();
    host.send(ROTATE).unwrap();
    host.restart();
    host.send(RECOVER).unwrap();
    let frame = host
        .send(r#"{"op":"render","page":0,"width":220}"#)
        .unwrap();
    assert_eq!(frame["confirmDisplay"], true);
    assert!(host.draft().with_extension("attempt").exists());
    host.send(DISPLAYED).unwrap();
    assert!(host.send(DISPLAYED).is_err());
    assert_eq!(host.restart()["draftBlocked"], false);
    assert_eq!(host.send(RECOVER).unwrap()["dirty"], true);
}

#[test]
fn large_scan_recovery_renders_a_reduced_view_and_keeps_original_bytes() {
    use base64::prelude::*;
    let (input, compressed) = super::session::codec_samples::large_scan();
    let mut host = Host::new();
    fs::write(host.input(), &input).unwrap();
    host.app.command(OPEN, &host.input()).unwrap();
    host.send(ROTATE).unwrap();
    assert_eq!(host.restart()["draft"], true);
    assert_eq!(host.send(RECOVER).unwrap()["dirty"], true);
    let frame = host
        .send(r#"{"op":"render","page":0,"width":120}"#)
        .unwrap();
    let url = frame["image"].as_str().unwrap();
    let data = url.strip_prefix("data:image/png;base64,").unwrap();
    let png = BASE64_STANDARD.decode(data).unwrap();
    let view = image::load_from_memory(&png).unwrap().into_rgb8();
    assert_eq!(view.dimensions(), (120, 240));
    assert_eq!(view.get_pixel(60, 120).0, [255, 0, 0]);
    host.send(DISPLAYED).unwrap();
    let copy = host.folder.join("scan.pdf");
    host.app.command(SAVE, &copy).unwrap();
    let saved = fs::read(copy).unwrap();
    assert!(saved.windows(compressed.len()).any(|b| b == compressed));
    assert_eq!(fs::read(host.input()).unwrap(), input);
}

#[test]
fn dead_pickers_cannot_clear_a_draft_after_failed_retry_or_reader_restart() {
    let mut host = Host::opened();
    host.send(ROTATE).unwrap();
    let edited = fs::read(host.draft()).unwrap();
    for restart in [false, true] {
        let path = host.folder.join(format!("Attempt-{restart}.pdf"));
        host.app.command(SAVE, &path).unwrap();
        if restart {
            assert_eq!(
                host.app.command(START, &host.folder).unwrap()["dirty"],
                true
            );
        } else {
            assert!(host.app.command(SAVE, &path).is_err());
        }
        assert!(host.send(r#"{"op":"saved"}"#).is_err());
        assert_eq!(fs::read(&path).unwrap(), edited);
        assert_eq!(fs::read(host.draft()).unwrap(), edited);
    }
    assert_eq!(host.restart()["draft"], true);
    assert_eq!(host.send(RECOVER).unwrap()["dirty"], true);
    assert_eq!(host.app.session.bytes().unwrap(), edited);
}

#[test]
fn refusing_recovery_before_parsing_keeps_the_draft_retryable() {
    use crate::budget::limited;
    use std::time::Duration;

    let mut host = Host::opened();
    host.send(ROTATE).unwrap();
    let edited = fs::read(host.draft()).unwrap();
    host.restart();
    for (ram, time) in [(1, Duration::from_secs(5)), (usize::MAX, Duration::ZERO)] {
        limited(ram, time, || assert!(host.send(RECOVER).is_err()));
        assert_eq!(host.restart()["draftBlocked"], false);
        assert_eq!(fs::read(host.draft()).unwrap(), edited);
    }
    assert_eq!(host.send(RECOVER).unwrap()["dirty"], true);
}

#[test]
fn quarantined_export_is_bounded_and_cleans_up_interrupted_writes() {
    use crate::budget::limited;
    use std::time::Duration;

    let mut host = Host::new();
    let data = vec![42; 129 * 1024 + 1];
    fs::write(host.draft(), &data).unwrap();
    assert!(host.send(RECOVER).is_err());
    let copy = host.folder.join("Unopened.pdf");
    limited(usize::MAX, Duration::ZERO, || {
        assert!(host.app.command(COPY_DRAFT, &copy).is_err());
    });
    assert!(!copy.exists());
    assert!(host.send(r#"{"op":"saved"}"#).is_err());
    limited(32 * 1024, Duration::from_secs(5), || {
        host.app.command(COPY_DRAFT, &copy).unwrap();
    });
    assert_eq!(fs::read(&copy).unwrap(), data);
    assert_eq!(host.restart()["draftBlocked"], true);
    assert_eq!(fs::read(host.draft()).unwrap(), data);
}

#[test]
fn incoming_documents_cannot_replace_edits_or_recovery_without_confirmation() {
    let mut host = Host::opened();
    host.send(ROTATE).unwrap();
    let changed = fs::read(host.draft()).unwrap();
    let staged = host.folder.join("handoff.pdf");
    fs::write(&staged, file(&["Incoming"]).as_slice()).unwrap();
    let incoming = json!({
        "op":"open", "discard":true, "confirmed":true, "name":"folder/Hello.pdf"
    })
    .to_string();
    assert!(host.app.command(&incoming, &staged).is_err());
    assert_eq!(host.app.session.bytes().unwrap(), changed);
    host.restart();
    assert!(host.app.command(&incoming, &staged).is_err());
    assert_eq!(fs::read(host.draft()).unwrap(), changed);
    host.send(r#"{"op":"discard","confirmed":true}"#).unwrap();
    let opened = host.app.command(&incoming, &staged).unwrap();
    assert_eq!(opened["name"], "Hello.pdf");
    assert_eq!(
        host.app.session.bytes().unwrap(),
        fs::read(&staged).unwrap()
    );
}

#[test]
fn incoming_display_names_are_short_labels_without_paths_or_controls() {
    use super::files::display_name;
    for label in [
        "",
        ".hidden",
        "dir/",
        "x\n.pdf",
        "x\u{202e}fdp.exe",
        &"w".repeat(210),
    ] {
        assert_eq!(display_name(Some(label)), "Document.pdf");
    }
    assert_eq!(display_name(Some(r"dir\東京.pdf")), "東京.pdf");
}
