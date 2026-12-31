//! The panels for new form fields, certificate signatures and the results of a comparison.

use bear_pdf_core::compare::Kind;
use bear_pdf_core::edit::Edit;
use bear_pdf_core::fields::{NewField, NewKind};
use bear_pdf_core::geometry::Rect;
use bear_pdf_core::trust::Trust;
use bear_pdf_core::verify::{Signature, State};
use egui::{RichText, TextEdit, Ui};

use crate::app::App;
use crate::clock;
use crate::jobs::Pick;
use crate::redline;
use crate::theme::Palette;
use crate::timeserver;
use crate::tools::Tool;
use crate::widgets::{Look, bar_button, heading};

pub fn new_field(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, app.tools.tool.words());
    ui.label(app.tools.tool.hint());
    ui.label("Name");
    ui.add(TextEdit::singleline(&mut app.tools.field_name).desired_width(f32::INFINITY));
    let entries = &mut app.tools.field_entries;
    match app.tools.tool {
        Tool::ListField => {
            ui.label("Entries, one to a line");
            ui.add(TextEdit::multiline(entries).desired_width(f32::INFINITY));
        }
        Tool::RadioButton => {
            ui.label("Value this button gives");
            ui.add(TextEdit::singleline(entries).desired_width(f32::INFINITY));
        }
        _ => {}
    }
}

pub fn place_field(app: &mut App, page: usize, area: Rect) {
    let typed = app.tools.field_entries.clone();
    let kind = match app.tools.tool {
        Tool::TextField => NewKind::Text,
        Tool::CheckBox => NewKind::CheckBox,
        Tool::RadioButton => NewKind::Radio(typed.trim().to_string()),
        _ => NewKind::Choice(
            typed
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect(),
        ),
    };
    let name = app.tools.field_name.trim().to_string();
    let field = NewField { name, kind };
    app.apply(Edit::AddField { page, area, field });
}

pub fn certificate(app: &mut App, ui: &mut Ui, p: &Palette) {
    heading(ui, p, "Certificate signature");
    ui.label(Tool::Certify.hint());
    let chosen = app.tools.certificate.as_ref().map(|c| c.0.clone());
    ui.label(chosen.map_or("No certificate chosen".to_string(), |n| format!("✓ {n}")));
    if bar_button(ui, &app.theme, "Choose certificate…", Look::Plain, true).clicked() {
        app.jobs.pick(Pick::Certificate);
    }
    ui.label("Its password");
    let password = TextEdit::singleline(&mut app.tools.certificate_password).password(true);
    ui.add(password.desired_width(f32::INFINITY));
    ui.label("Reason (optional)");
    ui.add(TextEdit::singleline(&mut app.tools.reason).desired_width(f32::INFINITY));
    redline::size_choice(app, ui);
    ui.label("Time server (optional)");
    let server = TextEdit::singleline(&mut app.time_server).hint_text("None: nothing is sent");
    ui.add(server.desired_width(f32::INFINITY));
    if !app.time_server.trim().is_empty() {
        ui.weak("Signing sends this server a fingerprint of the signature, not the file.");
    }
    ui.add_space(12.0);
    ui.weak("Sign last: any later change makes the signature invalid. Then save the file.");
}

pub fn place_signature(app: &mut App, page: usize, area: Rect, size: Option<f32>) {
    let Some((_, certificate)) = app.tools.certificate.clone() else {
        return app.jobs.pick(Pick::Certificate);
    };
    if app.tab().is_some_and(|t| t.password.is_some()) {
        app.message = "× Remove the file's password before signing".to_string();
        return;
    }
    app.apply(Edit::Sign {
        page,
        area,
        certificate,
        password: app.tools.certificate_password.clone(),
        reason: app.tools.reason.clone(),
        role: app.signer.role.trim().to_string(),
        time: clock::shown(clock::now()),
        picture: app
            .redline
            .with_picture
            .then(|| app.tools.signature.clone())
            .flatten(),
        size,
        stamper: timeserver::stamper(&app.time_server),
    });
}

/// Whether the signer is to be believed, and the time stamp if there is one.
fn believed(ui: &mut Ui, p: &Palette, signature: &Signature) {
    match signature.trust {
        Some(Trust::Trusted) => {
            ui.label("✓ Certificate from a trusted authority");
        }
        Some(Trust::Untrusted(why)) => {
            ui.label(RichText::new(format!("⚠ {why}")).color(p.warn));
        }
        None => {}
    }
    let Some(stamp) = &signature.stamp else {
        return;
    };
    ui.label(format!("Stamped {} by {}", stamp.when, stamp.by));
    if stamp.trust != Trust::Trusted {
        ui.label(RichText::new("⚠ The time server is not a trusted one").color(p.warn));
    }
}

/// The signatures the file carries and whether each still holds.
pub fn signatures(app: &mut App, ui: &mut Ui, p: &Palette) {
    let Some(tab) = app.tab() else {
        return;
    };
    if tab.info.signatures.is_empty() {
        return;
    }
    heading(ui, p, "In this file");
    for signature in &tab.info.signatures {
        let (words, color) = match signature.state {
            State::Intact => ("✓ Unchanged since signing", p.text),
            State::AddedTo => ("⚠ Signed part unchanged; more was added later", p.warn),
            State::Broken => ("× Changed since signing", p.fail),
            State::Unknown => ("⚠ Cannot be checked here", p.warn),
        };
        ui.label(&signature.signer);
        ui.label(RichText::new(words).color(color));
        believed(ui, p, signature);
    }
    ui.weak("Whether a certificate has since been withdrawn is not checked.");
    ui.add_space(12.0);
}

/// What the last comparison found; choosing an entry goes to its page.
pub fn changes(app: &mut App, ui: &mut Ui) {
    let Some(tab) = app.tabs.get_mut(app.active) else {
        return;
    };
    let Some(changes) = &tab.changes else {
        ui.weak("Use Document, Compare with… to see what differs from another file.");
        return;
    };
    if changes.is_empty() {
        ui.weak("No differences.");
    }
    let mut go = None;
    let rows = egui::Layout::top_down_justified(egui::Align::LEFT);
    ui.with_layout(rows, |ui| {
        for change in changes {
            let (mark, place) = match change.kind {
                Kind::Removed => ("− Removed", "old page"),
                Kind::Added => ("+ Added", "page"),
                Kind::Looks => ("• Looks", "page"),
            };
            let text = format!("{mark} · {place} {}\n{}", change.page + 1, change.words);
            if ui
                .add(egui::Button::selectable(false, text).wrap())
                .clicked()
            {
                go = Some(change.page);
            }
        }
    });
    if let Some(page) = go {
        tab.go_to(page);
    }
}
