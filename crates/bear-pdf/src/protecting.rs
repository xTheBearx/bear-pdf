//! The dialog that sets a password and what it lets a reader do.

use bear_pdf_core::protect::{Protection, Right};
use egui::Ui;

use crate::sheets::secret;

/// What has been typed and ticked so far.
pub struct ProtectForm {
    typed: String,
    again: String,
    /// Whether printing, copying and changing are allowed, in the order of `Right::ALL`.
    allowed: [bool; 3],
    /// The password that lifts the limits.
    owner: String,
}

const WORDS: [&str; 3] = ["Allow printing", "Allow copying", "Allow changes"];

impl ProtectForm {
    /// The dialog as it opens, with the limits the file has now.
    pub fn new(now: Option<&Protection>) -> Self {
        Self {
            typed: String::new(),
            again: String::new(),
            allowed: Right::ALL.map(|r| now.is_none_or(|p| p.allows(r))),
            owner: String::new(),
        }
    }

    fn limited(&self) -> bool {
        self.allowed.contains(&false)
    }

    /// What to protect the file with, or why it cannot be.
    pub fn protection(self) -> Result<Protection, &'static str> {
        if self.typed.is_empty() || self.typed != self.again {
            return Err("The two passwords must be the same and not empty.");
        }
        let mut protection = Protection::new(&self.typed);
        if !self.limited() {
            return Ok(protection);
        }
        if self.owner.is_empty() || self.owner == self.typed {
            return Err("To limit the file, give a second password that lifts the limits.");
        }
        for (right, allowed) in Right::ALL.into_iter().zip(self.allowed) {
            protection.set(right, allowed);
        }
        protection.owner = Some(self.owner);
        Ok(protection)
    }
}

pub fn body(ui: &mut Ui, form: &mut ProtectForm) {
    secret(ui, "New password", &mut form.typed);
    secret(ui, "Type it again", &mut form.again);
    ui.add_space(8.0);
    for (allowed, words) in form.allowed.iter_mut().zip(WORDS) {
        ui.checkbox(allowed, words);
    }
    if form.limited() {
        ui.label("Readers are asked to keep these limits; not every one does.");
        secret(ui, "Password that lifts them", &mut form.owner);
    }
}
