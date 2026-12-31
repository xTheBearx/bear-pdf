//! What to sign with: a certificate file, a key or card found on this computer, or a new
//! identity made for someone who has none.

use std::path::PathBuf;
use std::sync::Arc;

use bear_pdf_core::edit::{Opener, Signing};
use bear_pdf_core::verify::Signature;
use bear_pdf_keys::git::{self, Allowed};
use bear_pdf_keys::{Found, Places, Search};
use eframe::egui::{ScrollArea, TextEdit, Ui};

use crate::app::App;
use crate::dialogs::Dialog;
use crate::jobs::Pick;
use crate::sheets::{Sheet, secret};
use crate::tools::Chosen;
use crate::widgets::{Look, bar_button};

/// The keys last found, and where else to look.
#[derive(Default)]
pub struct Keys {
    pub places: Places,
    looking: bool,
    found: Vec<Arc<Found>>,
    notes: Vec<String>,
    /// The name and address git has, to start a new identity from.
    who: (String, String),
    /// The keys git believes, read the first time a signature is shown.
    allowed: Option<Vec<Allowed>>,
}

impl Keys {
    pub fn new(driver: String) -> Self {
        Self {
            places: Places { driver },
            ..Self::default()
        }
    }

    pub fn finished(&mut self, search: Search) {
        self.looking = false;
        self.found = search.found.into_iter().map(Arc::new).collect();
        self.notes = search.notes;
        self.who = (search.name, search.email);
    }

    /// Whom git's list of believed keys says the signer's key belongs to.
    pub fn believed_by_git(&mut self, signature: &Signature) -> Option<&str> {
        let allowed = self.allowed.get_or_insert_with(git::allowed);
        let listed = allowed.iter().find(|a| a.key == signature.key);
        listed.map(|a| a.who.as_str())
    }
}

/// A new identity being filled in.
#[derive(Default)]
pub struct IdentityForm {
    name: String,
    email: String,
    password: String,
    again: String,
    problem: Option<String>,
}

impl App {
    /// Shows the keys on this computer, looking for them afresh.
    pub fn look_for_keys(&mut self) {
        self.dialog = Some(Dialog::Form(Sheet::Keys));
        if !self.keys.looking {
            self.keys.looking = true;
            self.jobs.find_keys(self.keys.places.clone());
        }
    }

    pub fn new_identity(&mut self) {
        let mut name = self.signer.name.trim().to_string();
        if name.is_empty() {
            name = self.keys.who.0.clone();
        }
        self.dialog = Some(Dialog::Form(Sheet::NewIdentity(IdentityForm {
            name,
            email: self.keys.who.1.clone(),
            ..IdentityForm::default()
        })));
    }

    /// A new identity has been written, and is what gets signed with from now.
    pub fn identity_made(&mut self, made: Result<Option<(PathBuf, String)>, String>) {
        let (path, password) = match made {
            Ok(Some(made)) => made,
            Ok(None) => return,
            Err(why) => {
                let why = format!("No identity was made: {why}.");
                return self.dialog = Some(Dialog::Error(why));
            }
        };
        match std::fs::read(&path) {
            Ok(data) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.tools.certificate = Some(Chosen::File(name.into_owned(), Arc::new(data)));
                self.tools.certificate_password = password;
                self.message = format!("✓ Identity saved to {}", path.display());
            }
            Err(e) => self.dialog = Some(Dialog::Error(e.to_string())),
        }
    }
}

/// What is chosen to sign with, the ways to choose, and its password or PIN.
pub fn chosen(app: &mut App, ui: &mut Ui) {
    let (words, needs) = match &app.tools.certificate {
        None => ("Nothing chosen to sign with".to_string(), None),
        Some(Chosen::File(name, _)) => (format!("✓ {name}"), Some("Its password")),
        Some(Chosen::Key(key)) => (format!("✓ {} ({})", key.name, key.source), key.secret),
    };
    ui.label(words);
    let theme = &app.theme;
    let file = bar_button(ui, theme, "Certificate file…", Look::Plain, true).clicked();
    let keys = bar_button(ui, theme, "Keys and cards…", Look::Plain, true).clicked();
    let create = bar_button(ui, theme, "Create an identity…", Look::Plain, true).clicked();
    if file {
        app.jobs.pick(Pick::Certificate);
    }
    if keys {
        app.look_for_keys();
    }
    if create {
        app.new_identity();
    }
    if let Some(label) = needs {
        ui.label(label);
        let typed = TextEdit::singleline(&mut app.tools.certificate_password).password(true);
        ui.add(typed.desired_width(f32::INFINITY));
    }
}

/// How the signature is to be made with what was chosen.
pub fn signing(chosen: Chosen, password: String) -> Signing {
    match chosen {
        Chosen::File(_, certificate) => Signing::File {
            certificate,
            password,
        },
        Chosen::Key(key) => Signing::Held(Opener(Arc::new(move || key.open(&password)))),
    }
}

/// The list of keys found, one of which can be chosen.
pub fn body(app: &mut App, ui: &mut Ui) {
    if app.keys.looking {
        ui.spinner();
        ui.label("Looking for keys and cards…");
    } else if app.keys.found.is_empty() {
        ui.label("No signing keys or identities were found. You can create one.");
    }
    let chosen = match &app.tools.certificate {
        Some(Chosen::Key(key)) => Some(key.clone()),
        _ => None,
    };
    let mut pick = None;
    ScrollArea::vertical()
        .id_salt("keys")
        .max_height(260.0)
        .show(ui, |ui| {
            for key in &app.keys.found {
                let on = chosen.as_ref().is_some_and(|c| Arc::ptr_eq(c, key));
                let words = format!("{} · {}", key.name, key.source);
                if ui.radio(on, words).clicked() {
                    pick = Some(key.clone());
                }
                ui.weak(&key.detail);
            }
        });
    if let Some(key) = pick {
        app.tools.certificate = Some(Chosen::Key(key));
        app.tools.certificate_password.clear();
    }
    for note in &app.keys.notes {
        ui.weak(note);
    }
    ui.add_space(8.0);
    ui.label("Smart card driver (optional)");
    let driver = TextEdit::singleline(&mut app.keys.places.driver);
    ui.add(
        driver
            .hint_text("A PKCS #11 library, if OpenSC is not it")
            .desired_width(f32::INFINITY),
    );
}

/// "Create an identity" or "Look again", from the list of keys.
pub fn answer(app: &mut App, create: bool) {
    if create {
        app.new_identity();
    } else {
        app.look_for_keys();
    }
}

pub fn new_identity_body(ui: &mut Ui, form: &mut IdentityForm) {
    if let Some(problem) = &form.problem {
        ui.label(format!("× {problem}"));
    }
    ui.label("Your name");
    ui.text_edit_singleline(&mut form.name);
    ui.label("Email (optional)");
    ui.text_edit_singleline(&mut form.email);
    secret(ui, "Password for the file", &mut form.password);
    ui.label("The password again");
    ui.add(TextEdit::singleline(&mut form.again).password(true));
}

/// Asks where to save the identity, or says what is wrong with the form.
pub fn create(app: &mut App, mut form: IdentityForm) {
    let problem = if form.name.trim().is_empty() {
        Some("Type your name.".to_string())
    } else if form.password.chars().count() < bear_pdf_keys::create::SHORTEST {
        let least = bear_pdf_keys::create::SHORTEST;
        Some(format!("The password needs at least {least} characters."))
    } else if form.password != form.again {
        Some("The two passwords differ.".to_string())
    } else {
        None
    };
    if problem.is_some() {
        form.problem = problem;
        app.dialog = Some(Dialog::Form(Sheet::NewIdentity(form)));
    } else {
        app.jobs.make_identity(form.name, form.email, form.password);
    }
}
