//! The views, the tools and what the tool in hand is in the middle of.

use bear_pdf_core::annotate::Shape;
use bear_pdf_core::shape::Part;
use std::sync::Arc;

use bear_pdf_keys::Found;

use bear_pdf_core::geometry::{Point, Rect};
use bear_pdf_core::textedit::Run;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Read,
    Edit,
    Pages,
    Forms,
    Sign,
    Redline,
}

impl View {
    pub const ALL: [View; 6] = [
        View::Read,
        View::Edit,
        View::Pages,
        View::Forms,
        View::Sign,
        View::Redline,
    ];

    pub fn words(self) -> &'static str {
        match self {
            View::Read => "Read",
            View::Edit => "Edit",
            View::Pages => "Pages",
            View::Forms => "Forms",
            View::Sign => "Sign",
            View::Redline => "Redline",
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
            View::Sign => &[Tool::Signature, Tool::Stamp, Tool::Certify],
            View::Redline => &[
                Tool::Cloud,
                Tool::Strike,
                Tool::Comment,
                Tool::Callout,
                Tool::Arrow,
                Tool::Stamp,
                Tool::RevisionMark,
                Tool::RevisionTable,
                Tool::Measure,
            ],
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
    Stamp,
    Cloud,
    Strike,
    Comment,
    Callout,
    RevisionMark,
    RevisionTable,
    Measure,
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
            _ => self.redline_words(),
        }
    }

    fn redline_words(self) -> &'static str {
        match self {
            Tool::Stamp => "Stamp",
            Tool::Cloud => "Revision cloud",
            Tool::Strike => "Strike out",
            Tool::Comment => "Comment",
            Tool::Callout => "Callout",
            Tool::RevisionMark => "Revision mark",
            Tool::RevisionTable => "Revision table",
            Tool::Measure => "Measure",
            _ => "",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select if cfg!(target_os = "macos") => {
                "Drag to select text; double-click takes a word; ⌘C copies."
            }
            Tool::Select => "Drag to select text; double-click takes a word; Ctrl+C copies.",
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
            Tool::Certify => {
                "Choose what to sign with, then click or drag where the signature shows."
            }
            _ => self.redline_hint(),
        }
    }

    fn redline_hint(self) -> &'static str {
        match self {
            Tool::Stamp => "Click to use the size above, or drag for your own.",
            Tool::Cloud => "Drag around what changed.",
            Tool::Strike => "Drag over what is to be deleted.",
            Tool::Comment => "Click where the comment starts.",
            Tool::Callout => "Drag from what you mean to where the words go.",
            Tool::RevisionMark => "Click beside the change.",
            Tool::RevisionTable => "Click where the table goes. Later rows are added to it.",
            Tool::Measure => "Drag along the length to measure.",
            _ => "",
        }
    }
}

/// A drag that has not been let go.
pub struct Drag {
    pub page: usize,
    pub points: Vec<Point>,
}

/// A mark being dragged by one of its parts.
pub struct Grab {
    pub part: Part,
    pub from: Point,
    pub to: Point,
}

/// The mark chosen on the page, and what the panel holds of it until it is written.
pub struct Picked {
    pub tab: u64,
    pub page: usize,
    pub index: usize,
    pub grab: Option<Grab>,
    pub width: f32,
    pub size: f32,
    pub comment: String,
}

/// Words being typed on the page.
pub struct Typing {
    pub tab: u64,
    pub page: usize,
    /// The mark typed over, or none for a new one.
    pub over: Option<usize>,
    pub shape: Shape,
    pub color: [u8; 3],
    pub text: String,
    /// Not yet given the keyboard.
    pub fresh: bool,
}

/// A run of existing text being changed.
pub struct Editing {
    pub page: usize,
    pub run: Run,
    pub text: String,
}

pub struct Selection {
    /// The boxes to colour, each with its page.
    pub boxes: Vec<(usize, Rect)>,
    pub text: String,
}

/// What a certificate signature will be made with.
#[derive(Clone)]
pub enum Chosen {
    /// A certificate file's name and bytes.
    File(String, Arc<Vec<u8>>),
    /// A key in the system, on a card, or of the git identity.
    Key(Arc<Found>),
}

pub struct ToolState {
    pub tool: Tool,
    pub color: [u8; 3],
    pub width: f32,
    pub text_size: f32,
    pub drag: Option<Drag>,
    pub picked: Option<Picked>,
    pub typing: Option<Typing>,
    pub editing: Option<Editing>,
    pub selection: Option<Selection>,
    /// The page whose selected words were last clicked with the right button.
    pub copy_menu: Option<usize>,
    /// Where the drag that is selecting text began.
    pub anchor: Option<(usize, Point)>,
    pub redactions: Vec<(usize, Rect)>,
    pub picture: Option<Arc<Vec<u8>>>,
    pub signature: Option<Arc<Vec<u8>>>,
    /// What a new form field is to be called, and its list entries or button value.
    pub field_name: String,
    pub field_entries: String,
    /// What to sign with, its password or PIN, and the reason for signing.
    pub certificate: Option<Chosen>,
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
            picked: None,
            typing: None,
            editing: None,
            selection: None,
            copy_menu: None,
            anchor: None,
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
        self.picked = None;
        self.editing = None;
        self.selection = None;
        self.anchor = None;
        self.redactions.clear();
    }

    pub fn take_up(&mut self, tool: Tool) {
        if self.tool != tool {
            self.tool = tool;
            self.picked = None;
            self.editing = None;
            self.drag = None;
            self.field_entries.clear();
        }
    }
}
