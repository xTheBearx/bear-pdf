//! The views, the tools and what the tool in hand is in the middle of.

use std::sync::Arc;

use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::textedit::Run;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Read,
    Edit,
    Pages,
    Forms,
    Sign,
}

impl View {
    pub const ALL: [View; 5] = [View::Read, View::Edit, View::Pages, View::Forms, View::Sign];

    pub fn words(self) -> &'static str {
        match self {
            View::Read => "Read",
            View::Edit => "Edit",
            View::Pages => "Pages",
            View::Forms => "Forms",
            View::Sign => "Sign",
        }
    }

    /// The tools of this view's page bar; the first is in hand when the view opens.
    pub fn tools(self) -> &'static [Tool] {
        match self {
            View::Read => &[Tool::Select, Tool::Highlight, Tool::Note],
            View::Edit => &[
                Tool::EditText,
                Tool::AddText,
                Tool::Image,
                Tool::Draw,
                Tool::Rectangle,
                Tool::Ellipse,
                Tool::Arrow,
                Tool::Redact,
            ],
            View::Pages => &[],
            View::Forms => &[
                Tool::Fill,
                Tool::TextField,
                Tool::CheckBox,
                Tool::RadioButton,
                Tool::ListField,
            ],
            View::Sign => &[Tool::Signature, Tool::Certify],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Highlight,
    Note,
    EditText,
    AddText,
    Image,
    Draw,
    Rectangle,
    Ellipse,
    Arrow,
    Redact,
    Signature,
    Fill,
    TextField,
    CheckBox,
    RadioButton,
    ListField,
    Certify,
}

impl Tool {
    pub fn words(self) -> &'static str {
        match self {
            Tool::Select => "Select",
            Tool::Highlight => "Highlight",
            Tool::Note => "Add note",
            Tool::EditText => "Edit text",
            Tool::AddText => "Add text",
            Tool::Image => "Image",
            Tool::Draw => "Draw",
            Tool::Rectangle => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Arrow => "Arrow",
            Tool::Redact => "Redact",
            Tool::Signature => "Place signature",
            Tool::Fill => "Fill in",
            Tool::TextField => "New text field",
            Tool::CheckBox => "New tick box",
            Tool::RadioButton => "New round button",
            Tool::ListField => "New list",
            Tool::Certify => "Sign with certificate",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select if cfg!(target_os = "macos") => {
                "Drag over words to select them; ⌘C copies."
            }
            Tool::Select => "Drag over words to select them; Ctrl+C copies.",
            Tool::Highlight => "Drag over words to highlight them.",
            Tool::Note => "Click where the note belongs.",
            Tool::EditText => "Click on a line of text to change it.",
            Tool::AddText => "Click where the text should start.",
            Tool::Image => "Choose a picture, then drag out its place.",
            Tool::Draw => "Draw with the mouse button held.",
            Tool::Rectangle | Tool::Ellipse | Tool::Arrow => "Drag to draw the shape.",
            Tool::Redact => "Drag over what must be removed, then press Redact.",
            Tool::Signature => "Choose a picture of your signature, then drag out its place.",
            Tool::Fill => "Type in the fields listed at the right.",
            Tool::TextField | Tool::CheckBox | Tool::ListField => {
                "Name the field, then drag out its box."
            }
            Tool::RadioButton => "Buttons with the same name form one group.",
            Tool::Certify => "Choose a certificate, then drag out where the signature shows.",
        }
    }
}

/// A drag that has not been let go.
pub struct Drag {
    pub page: usize,
    pub points: Vec<Point>,
}

/// Words being typed for a new note or text.
pub struct Draft {
    pub page: usize,
    pub at: Point,
    pub text: String,
}

/// A run of existing text being changed.
pub struct Editing {
    pub page: usize,
    pub run: Run,
    pub text: String,
}

pub struct Selection {
    pub page: usize,
    pub boxes: Vec<Rect>,
    pub text: String,
}

pub struct ToolState {
    pub tool: Tool,
    pub color: [u8; 3],
    pub width: f32,
    pub text_size: f32,
    pub drag: Option<Drag>,
    pub draft: Option<Draft>,
    pub editing: Option<Editing>,
    pub selection: Option<Selection>,
    pub redactions: Vec<(usize, Rect)>,
    pub picture: Option<Arc<Vec<u8>>>,
    pub signature: Option<Arc<Vec<u8>>>,
    /// What a new form field is to be called, and its list entries or button value.
    pub field_name: String,
    pub field_entries: String,
    /// The certificate file to sign with, its name, password and the reason for signing.
    pub certificate: Option<(String, Arc<Vec<u8>>)>,
    pub certificate_password: String,
    pub reason: String,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            tool: Tool::Select,
            color: [217, 48, 37],
            width: 2.0,
            text_size: 12.0,
            drag: None,
            draft: None,
            editing: None,
            selection: None,
            redactions: Vec::new(),
            picture: None,
            signature: None,
            field_name: String::new(),
            field_entries: String::new(),
            certificate: None,
            certificate_password: String::new(),
            reason: String::new(),
        }
    }
}

impl ToolState {
    /// Drops everything tied to places in the current file.
    pub fn clear(&mut self) {
        self.drag = None;
        self.draft = None;
        self.editing = None;
        self.selection = None;
        self.redactions.clear();
    }

    pub fn take_up(&mut self, tool: Tool) {
        if self.tool != tool {
            self.tool = tool;
            self.draft = None;
            self.editing = None;
            self.drag = None;
            self.field_entries.clear();
        }
    }
}
