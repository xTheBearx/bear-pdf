//! The identity of this build and the release certificate used for updates.

use super::{App, Context, Look, Ui, Version, bar_button};
use sha2::{Digest, Sha256};

pub(super) fn build() -> String {
    let arch = std::env::consts::ARCH;
    format!("Bear PDF {} ({arch})", Version::current())
}

pub(super) fn notes(ctx: &Context, version: Version) {
    let url = format!("https://github.com/xTheBearx/bear-pdf/releases/tag/v{version}");
    ctx.open_url(egui::OpenUrl::new_tab(url));
}

fn fingerprint() -> String {
    use std::fmt::Write;
    let certificate = include_bytes!("../../../../packaging/Bear-Windows.cer");
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(certificate) {
        write!(hex, "{byte:02X}").expect("writing to a String");
    }
    hex
}

pub(super) fn details(app: &App, ui: &mut Ui) {
    ui.collapsing("Signing details", |ui| {
        ui.label("Expected publisher for updates and Windows installers");
        ui.strong("xTheBearx");
        ui.label("Certificate fingerprint (SHA-256)");
        let hex = fingerprint();
        let (first, last) = hex.split_at(32);
        ui.monospace(format!("{first}\n{last}"));
        if bar_button(ui, &app.theme, "Copy fingerprint", Look::Plain, true).clicked() {
            ui.ctx().copy_text(hex);
        }
    });
}

pub(crate) fn about(app: &App, ui: &mut Ui) {
    ui.strong(build());
    ui.label("A PDF viewer and editor.");
    ui.weak("Free software under the GNU GPL, version 3, without any warranty.");
    if bar_button(ui, &app.theme, "Release notes", Look::Plain, true).clicked() {
        notes(ui.ctx(), Version::current());
    }
    details(app, ui);
}

#[test]
fn about_identifies_this_build_and_the_expected_release_certificate() {
    let version = env!("CARGO_PKG_VERSION");
    let arch = std::env::consts::ARCH;
    assert_eq!(build(), format!("Bear PDF {version} ({arch})"));
    let expected = "160C2F72951DE003913995F9FFCA7205\
                    4886BE70D5067376BACDC0DE1D62304A";
    assert_eq!(fingerprint(), expected);
}
