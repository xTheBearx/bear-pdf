//! Serial document service shared by the Android and Apple hosts.

mod bridge;
mod files;
mod session;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde_json::{Value, json};
use session::Session;

type Reply = Result<Value, String>;

#[derive(Default)]
struct App {
    session: Session,
    directory: Option<PathBuf>,
}

static APP: LazyLock<Mutex<App>> = LazyLock::new(Mutex::default);

fn dispatch(request: &str, path: &str) -> String {
    let mut app = APP.lock().unwrap_or_else(|e| e.into_inner());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        app.command(request, Path::new(path))
    }));
    let reply = match result {
        Ok(Ok(mut fields)) => {
            fields["ok"] = true.into();
            fields
        }
        Ok(Err(error)) => json!({"ok": false, "error": error}),
        Err(_) => json!({"ok": false, "error": "Could not run the command."}),
    };
    reply.to_string()
}

impl App {
    fn command(&mut self, request: &str, path: &Path) -> Reply {
        if request.len() > 256 * 1024 {
            return Err("The command is too large.".into());
        }
        let parsed = serde_json::from_str(request);
        let mut req: Value = parsed.map_err(|_| "Invalid request.")?;
        if req["op"] == "start" {
            return self.start(path);
        }
        let dir = self.directory.as_ref().ok_or("Start Bear PDF first.")?;
        let draft = dir.join("recovery.pdf");
        match req["op"].as_str() {
            Some("open") => self.open(path, &req, &draft),
            Some("close") => self.close(&req, &draft),
            Some("discard" | "recover") => self.recovery(&req, &draft),
            Some("save") => self.save(path),
            Some("recovered") => Err("Use Recover instead.".into()),
            _ => {
                // The wire id identifies a reply, not a form field.
                if req["op"] == "fill" {
                    req["id"] = req["field"].take();
                }
                self.apply(&req, &draft)
            }
        }
    }

    fn start(&mut self, path: &Path) -> Reply {
        if !path.is_absolute() || !path.is_dir() {
            return Err("The private recovery folder is unavailable.".into());
        }
        if self.directory.as_deref().is_some_and(|old| old != path) {
            return Err("The recovery folder changed. Restart Bear PDF.".into());
        }
        files::cleanup(&path.join("recovery.pdf"))?;
        self.directory = Some(path.to_owned());
        if self.session.bytes().is_ok() {
            return self.session.request(&json!({"op":"state"}));
        }
        Ok(json!({"draft": path.join("recovery.pdf").exists()}))
    }

    fn open(&mut self, path: &Path, req: &Value, draft: &Path) -> Reply {
        if self.dirty() || draft.exists() {
            return Err("Save or discard your changes first.".into());
        }
        let name = req["name"].as_str().unwrap_or("Document.pdf");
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
        Ok(json!({}))
    }

    fn recovery(&mut self, req: &Value, draft: &Path) -> Reply {
        if self.session.bytes().is_ok() {
            return Err("Close the current file first.".into());
        }
        if req["op"] == "recover" {
            self.session.open(files::read(draft)?, "Recovered.pdf")?;
            return self.session.request(&json!({"op":"recovered"}));
        }
        if req["confirmed"] != true {
            return Err("Confirm before discarding the recovery copy.".into());
        }
        files::remove(draft)?;
        Ok(json!({}))
    }

    fn save(&mut self, path: &Path) -> Reply {
        files::write_new(path, self.session.bytes()?)?;
        self.session.preparing_save()?;
        // Only the native provider's later acknowledgement marks it saved.
        Ok(json!({}))
    }

    fn apply(&mut self, req: &Value, draft: &Path) -> Reply {
        let mut reply = self.session.request(req)?;
        let changed = req["op"] != "go" && req["op"] != "state";
        if changed && reply["dirty"].is_boolean() {
            let result = if reply["dirty"] == true {
                files::replace(draft, self.session.bytes()?)
            } else {
                files::remove(draft)
            };
            if result.is_err() {
                reply["warning"] = "Recovery failed. Save a copy now.".into();
            }
        }
        Ok(reply)
    }
}
