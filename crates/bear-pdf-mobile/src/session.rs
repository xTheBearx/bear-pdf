//! Routes commands for one open document through the shared PDF engine.

mod changes;
mod guard;
#[cfg(test)]
mod tests;
mod versions;
mod view;

use std::sync::Arc;

use bear_pdf_core::{edit, history::Bytes, render::Source};
use serde_json::{Value, json};
use versions::Versions;

type Reply = Result<Value, String>;

pub(super) const MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Session {
    file: Option<File>,
}

struct File {
    name: String,
    read_only: bool,
    source: Source,
    versions: Versions,
}

impl Session {
    pub(super) fn open(&mut self, bytes: Vec<u8>, name: &str) -> Reply {
        // Keep the old document intact through every fallible step.
        let read_only = guard::check(&bytes)?;
        let bytes = Arc::new(bytes);
        let file = File {
            name: name.to_owned(),
            read_only,
            source: source(&bytes)?,
            versions: Versions::new(bytes),
        };
        let state = file.state();
        self.file = Some(file);
        Ok(state)
    }

    pub(super) fn bytes(&self) -> Result<&[u8], String> {
        let file = self.file.as_ref().ok_or("Open a PDF first.")?;
        Ok(file.versions.current().bytes.as_slice())
    }

    pub(super) fn preparing_save(&mut self) -> Result<&[u8], String> {
        let file = self.file.as_mut().ok_or("Open a PDF first.")?;
        file.versions.prepare_save();
        self.bytes()
    }

    pub(super) fn request(&mut self, req: &Value) -> Reply {
        let file = self.file.as_mut().ok_or("Open a PDF first.")?;
        let op = req["op"].as_str().ok_or("Choose a command.")?;
        match op {
            "state" => Ok(file.state()),
            "render" => file.render(req),
            "text" => file.text(req),
            "search" => file.search(req),
            "forms" => file.forms(),
            "notes" => file.notes(),
            _ => file.update(op, req),
        }
    }
}

fn source(bytes: &Bytes) -> Result<Source, String> {
    let source = Source::new(bytes.clone()).map_err(|e| e.to_string())?;
    if source.page_count() == 0 {
        return Err("There are no pages in this PDF.".into());
    }
    if !source.geometries().iter().all(view::supported) {
        return Err("A page in this file has an unsupported size.".into());
    }
    Ok(source)
}

impl File {
    fn page(&self) -> usize {
        self.versions.current().page
    }

    fn page_index(&self, req: &Value, key: &str) -> Result<usize, String> {
        req[key]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n < self.source.page_count())
            .ok_or_else(|| "Choose a page in this document.".into())
    }

    fn state(&self) -> Value {
        json!({
            "name": self.name,
            "pages": self.source.page_count(),
            "page": self.page(),
            "dirty": self.versions.dirty(),
            "undo": self.versions.can_undo(),
            "redo": self.versions.can_redo(),
            "readOnly": self.read_only,
        })
    }

    fn update(&mut self, op: &str, req: &Value) -> Reply {
        match op {
            "go" => self.versions.select(self.page_index(req, "page")?),
            "saved" => self.versions.saved()?,
            "recovered" => self.versions.recovered(),
            "undo" => self.source = self.versions.step(-1)?,
            "redo" => self.source = self.versions.step(1)?,
            _ => self.change(op, req)?,
        }
        Ok(self.state())
    }

    fn change(&mut self, op: &str, req: &Value) -> Result<(), String> {
        if self.read_only {
            return Err("This signed document is read-only.".into());
        }
        let (edit, page) = self.edit(op, req)?;
        let current = &self.versions.current().bytes;
        let bytes = edit::apply(current, &edit).map_err(|e| e.to_string())?;
        guard::check_size(bytes.len())?;
        let bytes = Arc::new(bytes);
        let next = source(&bytes)?;
        if page >= next.page_count() {
            return Err("The changed page could not be read.".into());
        }
        self.versions.push(bytes, page);
        self.source = next;
        Ok(())
    }
}
