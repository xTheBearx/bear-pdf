//! Serial document service shared by the Android and Apple hosts.

mod bridge;
mod budget;
mod files;
mod session;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde_json::{Value, json};
use session::Session;

type Reply<T = Value> = Result<T, String>;

#[derive(Default, PartialEq)]
enum Recovery {
    #[default]
    Idle,
    Opened,
    Rendered,
}

#[derive(Default)]
struct App {
    session: Session,
    directory: Option<PathBuf>,
    recovery: Recovery,
    copying_draft: bool,
}

static APP: LazyLock<Mutex<App>> = LazyLock::new(Mutex::default);

fn dispatch(request: &str, path: &str) -> String {
    let mut app = APP.lock().unwrap_or_else(|e| e.into_inner());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        budget::run(|| app.command(request, Path::new(path)))
    }));
    let mut reply = match result {
        Ok(Ok(mut fields)) => {
            fields["ok"] = true.into();
            fields
        }
        Ok(Err(error)) => json!({"ok": false, "error": error}),
        Err(_) => json!({"ok": false, "error": "Could not run the command."}),
    };
    if reply["ok"] == false && app.blocked_draft() {
        reply["draftBlocked"] = true.into();
    }
    budget::encode(&reply)
}

impl App {
    fn command(&mut self, request: &str, path: &Path) -> Reply {
        if request.len() > 256 * 1024 {
            return Err("The command is too large.".into());
        }
        let parsed = serde_json::from_str(request);
        let req: Value = parsed.map_err(|_| "Invalid request.")?;
        if req["op"] == "start" {
            return self.start(path);
        }
        let dir = self.directory.as_ref().ok_or("Start Bear PDF first.")?;
        let draft = dir.join("recovery.pdf");
        match req["op"].as_str() {
            Some("open") => self.open(path, &req, &draft),
            Some("close") => self.close(&req, &draft),
            Some("discard" | "recover") => self.recovery(&req, &draft),
            Some("displayed") => self.confirm_display(&draft),
            Some("save") => match req["draft"] {
                Value::Bool(true) => self.export_raw(path, &draft),
                _ => self.save(path),
            },
            Some("recovered") => Err("Use Recover instead.".into()),
            _ => self.apply(req, &draft),
        }
    }

    fn confirm_display(&mut self, draft: &Path) -> Reply {
        if self.recovery != Recovery::Rendered {
            return Err("No recovered page is ready.".into());
        }
        files::clear_attempt(draft)?;
        self.recovery = Recovery::Idle;
        Ok(json!({}))
    }

    fn start(&mut self, path: &Path) -> Reply {
        if !path.is_absolute() || !path.is_dir() {
            return Err("The private recovery folder is unavailable.".into());
        }
        if self.directory.as_deref().is_some_and(|old| old != path) {
            return Err("The recovery folder changed. Restart Bear PDF.".into());
        }
        let draft = path.join("recovery.pdf");
        files::cleanup(&draft)?;
        let has_draft = files::has_draft(&draft)?;
        if !has_draft {
            files::clear_attempt(&draft)?;
        }
        self.copying_draft = false;
        self.session.cancel_save();
        self.directory = Some(path.to_owned());
        if self.session.bytes().is_ok() {
            return self.session.request(&json!({"op":"state"}));
        }
        Ok(json!({
            "draft": has_draft,
            "draftBlocked": files::blocked(&draft)
        }))
    }

    fn blocked_draft(&self) -> bool {
        self.session.bytes().is_err()
            && self
                .directory
                .as_ref()
                .is_some_and(|dir| files::blocked(&dir.join("recovery.pdf")))
    }

    // No parser, edit, or acknowledgement may clear a quarantined draft.
    // Even after a successful export, deletion needs confirmation.
    fn export_raw(&mut self, path: &Path, draft: &Path) -> Reply {
        if !self.blocked_draft() {
            return Err("There is no interrupted recovery copy.".into());
        }
        self.copying_draft = false;
        files::copy_draft(draft, path)?;
        self.copying_draft = true;
        Ok(json!({}))
    }

    fn open(&mut self, path: &Path, req: &Value, draft: &Path) -> Reply {
        if self.dirty() || files::has_draft(draft)? {
            return Err("Save or discard your changes first.".into());
        }
        let name = files::display_name(req["name"].as_str());
        self.session.open(files::read(path)?, name)
    }

    fn dirty(&mut self) -> bool {
        self.session
            .request(&json!({"op":"state"}))
            .is_ok_and(|state| state["dirty"] == true)
    }

    fn close(&mut self, req: &Value, draft: &Path) -> Reply {
        self.session.bytes()?;
        if self.dirty() && req["discard"] != true {
            return Err("Save or discard your changes first.".into());
        }
        files::remove(draft)?;
        self.session = Session::default();
        self.recovery = Recovery::Idle;
        Ok(json!({}))
    }

    fn recovery(&mut self, req: &Value, draft: &Path) -> Reply {
        if self.session.bytes().is_ok() {
            return Err("Close the current file first.".into());
        }
        self.copying_draft = false;
        if req["op"] == "recover" {
            // Resource refusal before parsing is safe to retry. A failed
            // parse or interrupted first display still leaves the marker.
            if files::blocked(draft) {
                return Err("Recovery paused. Save the unopened draft.".into());
            }
            let bytes = files::read(draft)?;
            files::begin_attempt(draft)?;
            self.session.open(bytes, "Recovered.pdf")?;
            self.recovery = Recovery::Opened;
            return self.session.request(&json!({"op":"recovered"}));
        }
        if req["confirmed"] != true {
            return Err("Confirm before discarding the recovery copy.".into());
        }
        files::remove(draft)?;
        Ok(json!({}))
    }

    fn save(&mut self, path: &Path) -> Reply {
        // A failed retry must not leave an older acknowledgement valid.
        self.copying_draft = false;
        self.session.cancel_save();
        budget::checkpoint()?;
        files::write_new(path, self.session.bytes()?)?;
        self.session.preparing_save()?;
        // Only the native provider's later acknowledgement marks it saved.
        Ok(json!({}))
    }

    fn apply(&mut self, mut req: Value, draft: &Path) -> Reply {
        if req["op"] == "saved" && self.copying_draft {
            self.copying_draft = false;
            return Ok(json!({"copied": true}));
        }
        // The wire id identifies a reply independently of the form field.
        if req["op"] == "fill" {
            req["id"] = req["field"].take();
        }
        let mut reply = self.session.request(&req)?;
        let frame = req["op"] == "render" && req["preview"] != true && req.get("region").is_none();
        if frame && self.recovery != Recovery::Idle {
            self.recovery = Recovery::Rendered;
            reply["confirmDisplay"] = true.into();
        }
        let changed = req["op"] != "go" && req["op"] != "state";
        if changed && reply["dirty"].is_boolean() {
            self.persist(draft, &mut reply)?;
        }
        Ok(reply)
    }

    fn persist(&mut self, draft: &Path, reply: &mut Value) -> Reply<()> {
        let dirty = reply["dirty"] == true;
        let result = if dirty {
            files::replace(draft, self.session.bytes()?)
        } else {
            files::remove(draft)
        };
        if result.is_err() {
            reply["warning"] = "Recovery failed. Save a copy now.".into();
        } else if !dirty {
            self.recovery = Recovery::Idle;
        }
        Ok(())
    }
}
