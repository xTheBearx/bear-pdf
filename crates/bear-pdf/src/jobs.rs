//! Runs slow work, file dialogs included, away from the window's thread.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use bear_pdf_core::Error;
use bear_pdf_core::edit::{self, Edit};
use bear_pdf_core::history::Bytes;
use bear_pdf_core::render::Source;
use bear_pdf_core::text;
use bear_pdf_core::textedit::{self, Run};

use crate::doc::DocInfo;
use crate::recovery;

/// What a file chosen in a dialog is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pick {
    Open,
    InsertFile,
    Picture,
    Signature,
}

/// The answer of a finished job.
pub enum Done {
    Read {
        path: PathBuf,
        result: Result<(Bytes, DocInfo), String>,
        recovered: bool,
    },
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
    Exported(Result<(), String>),
    ExportTo {
        bytes: Bytes,
        pages: Vec<usize>,
        path: PathBuf,
    },
    Found {
        tab: u64,
        query: String,
        hits: Vec<(usize, bear_pdf_core::geometry::Rect)>,
    },
    RunFound {
        tab: u64,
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

    pub fn take(&self) -> Vec<Done> {
        self.receiver.try_iter().collect()
    }

    /// Reads a file, or with `from` the recovered copy that belongs to `path`.
    pub fn read(&self, path: PathBuf, from: Option<PathBuf>) {
        self.spawn(move || {
            let recovered = from.is_some();
            let result = std::fs::read(from.as_ref().unwrap_or(&path))
                .map_err(|e| e.to_string())
                .and_then(|data| {
                    let bytes = Arc::new(data);
                    let info = DocInfo::read(&bytes).map_err(|e| e.to_string())?;
                    Ok((bytes, info))
                });
            Done::Read {
                path,
                result,
                recovered,
            }
        });
    }

    pub fn change(&self, tab: u64, path: PathBuf, base: Bytes, change: Edit) {
        self.spawn(move || {
            let result = edit::apply(&base, &change).and_then(|out| {
                let info = DocInfo::read(&Arc::new(out.clone()))?;
                // A full disk must not lose the change that was just made.
                if let Err(e) = recovery::keep(&path, &out) {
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

    pub fn save(&self, tab: u64, path: PathBuf, bytes: Bytes) {
        self.spawn(move || {
            let result = write_safely(&path, &bytes).map_err(|e| e.to_string());
            Done::Saved {
                tab,
                path,
                bytes,
                result,
            }
        });
    }

    pub fn export(&self, bytes: Bytes, pages: Vec<usize>, path: PathBuf) {
        self.spawn(move || {
            let result = edit::extract(&bytes, &pages)
                .map_err(|e| e.to_string())
                .and_then(|out| write_safely(&path, &out).map_err(|e| e.to_string()));
            Done::Exported(result)
        });
    }

    pub fn find(&self, tab: u64, source: Arc<Source>, query: String) {
        self.spawn(move || {
            let mut hits = Vec::new();
            for page in 0..source.page_count() {
                let lines = text::lines(text::letters(&source, page).unwrap_or_default());
                hits.extend(text::search(&lines, &query).into_iter().map(|r| (page, r)));
            }
            Done::Found { tab, query, hits }
        });
    }

    pub fn find_run(
        &self,
        tab: u64,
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
                Pick::InsertFile => dialog
                    .add_filter("PDF", &["pdf"])
                    .pick_file()
                    .map(|p| vec![p]),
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

    pub fn pick_save(&self, tab: u64, suggestion: String) {
        self.spawn(move || Done::SaveAs {
            tab,
            path: save_dialog(&suggestion),
        });
    }

    pub fn pick_export(&self, bytes: Bytes, pages: Vec<usize>, suggestion: String) {
        self.spawn(move || match save_dialog(&suggestion) {
            Some(path) => Done::ExportTo { bytes, pages, path },
            None => Done::Exported(Ok(())),
        });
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
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".bear-part");
    let temporary = PathBuf::from(temporary);
    let written = std::fs::write(&temporary, bytes).and_then(|()| {
        if let Ok(old) = std::fs::metadata(path) {
            std::fs::set_permissions(&temporary, old.permissions())?;
        }
        std::fs::rename(&temporary, path)
    });
    if written.is_err() {
        // Nothing to do if even the cleanup fails.
        let _ = std::fs::remove_file(&temporary);
    }
    written
}
