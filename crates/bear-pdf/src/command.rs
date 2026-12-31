//! Every command of the program, with its words and keys: menus, buttons and keys all use these.

use egui::{Key, KeyboardShortcut, Modifiers};

use crate::tools::{Tool, View};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Open,
    Save,
    SaveAs,
    Extract,
    Print,
    CloseTab,
    CloseOthers,
    ReopenTab,
    Quit,
    Undo,
    Redo,
    Copy,
    Find,
    Show(View),
    Use(Tool),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleSide,
    RotateView,
    TwoPages,
    NextPage,
    PreviousPage,
    FirstPage,
    LastPage,
    GoToPage,
    FitWidth,
    FitPage,
    FullScreen,
    RotateLeft,
    RotateRight,
    DeletePages,
    MoveEarlier,
    MoveLater,
    InsertFile,
    Split,
    Recognise,
    Reduce,
    Password,
    Compare,
    Batch,
    Publish,
    ExportMarkups,
    ExportPictures,
    ExportText,
    Details,
    Bookmark,
    PageNumbers,
    Watermark,
    Crop,
    PageSize,
    ExtractPictures,
    FromPictures,
    Theme(egui::ThemePreference),
    /// Whether a click on a link in a file follows it.
    FollowLinks,
    /// Whether the files opened lately are remembered.
    RememberRecent,
    Search,
    ShortcutList,
    Help,
    Diagnostics,
    Updates,
    About,
}

/// How the command key is written in tooltips and hints.
pub const CMD: &str = if cfg!(target_os = "macos") {
    "⌘"
} else {
    "Ctrl+"
};

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers {
    alt: false,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: true,
};

/// The commands that have keys. Those with Shift come first so that they are matched first.
pub const KEYS: [(Command, Modifiers, Key); 32] = [
    (Command::SaveAs, CTRL_SHIFT, Key::S),
    (Command::ReopenTab, CTRL_SHIFT, Key::T),
    (Command::Open, CTRL, Key::O),
    (Command::Save, CTRL, Key::S),
    (Command::Print, CTRL, Key::P),
    (Command::CloseTab, CTRL, Key::W),
    (Command::Quit, CTRL, Key::Q),
    (Command::Undo, CTRL, Key::Z),
    (Command::Redo, CTRL, Key::Y),
    // Arrives as a copy event rather than a key: listed for the menus and the key list.
    (Command::Copy, CTRL, Key::C),
    (Command::Find, CTRL, Key::F),
    (Command::Show(View::Read), CTRL, Key::Num1),
    (Command::Show(View::Edit), CTRL, Key::Num2),
    (Command::Show(View::Pages), CTRL, Key::Num3),
    (Command::Show(View::Forms), CTRL, Key::Num4),
    (Command::Show(View::Sign), CTRL, Key::Num5),
    (Command::Show(View::Redline), CTRL, Key::Num6),
    (Command::ZoomIn, CTRL, Key::Plus),
    (Command::ZoomIn, CTRL, Key::Equals),
    (Command::ZoomOut, CTRL, Key::Minus),
    (Command::ZoomReset, CTRL, Key::Num0),
    (Command::NextPage, Modifiers::NONE, Key::PageDown),
    (Command::PreviousPage, Modifiers::NONE, Key::PageUp),
    (Command::FirstPage, Modifiers::NONE, Key::Home),
    (Command::LastPage, Modifiers::NONE, Key::End),
    (Command::GoToPage, CTRL, Key::G),
    (Command::FullScreen, Modifiers::NONE, Key::F11),
    (Command::RotateRight, CTRL, Key::R),
    (Command::RotateLeft, CTRL_SHIFT, Key::R),
    (Command::Help, Modifiers::NONE, Key::F1),
    (Command::Search, CTRL, Key::K),
    (Command::ShortcutList, Modifiers::NONE, Key::Questionmark),
];

impl Command {
    pub fn words(self) -> &'static str {
        match self {
            Command::Open => "Open…",
            Command::Save => "Save",
            Command::SaveAs => "Save a copy…",
            Command::Extract => "Extract pages…",
            Command::Print => "Print…",
            Command::CloseTab => "Close tab",
            Command::ReopenTab => "Open closed tab again",
            Command::Quit => "Quit",
            Command::Undo => "Undo",
            Command::Redo => "Redo",
            Command::Copy => "Copy",
            Command::Find => "Find",
            Command::Show(view) => view.words(),
            Command::Use(tool) => tool.words(),
            Command::Theme(_) | Command::FollowLinks | Command::RememberRecent => {
                self.setting_words()
            }
            Command::Help | Command::Diagnostics | Command::Updates => self.help_words(),
            Command::About => "About Bear PDF",
            Command::ZoomIn
            | Command::ZoomOut
            | Command::ZoomReset
            | Command::ToggleSide
            | Command::RotateView
            | Command::TwoPages
            | Command::NextPage
            | Command::PreviousPage
            | Command::FirstPage
            | Command::LastPage
            | Command::GoToPage
            | Command::FitWidth
            | Command::FitPage
            | Command::FullScreen
            | Command::Search
            | Command::ShortcutList => self.view_words(),
            Command::PageNumbers
            | Command::Watermark
            | Command::Crop
            | Command::PageSize
            | Command::ExtractPictures
            | Command::FromPictures => self.marking_words(),
            _ => self.page_words(),
        }
    }

    /// The words of the commands that add to pages or deal in pictures.
    fn marking_words(self) -> &'static str {
        match self {
            Command::PageNumbers => "Page numbers…",
            Command::Watermark => "Watermark…",
            Command::Crop => "Crop pages…",
            Command::PageSize => "Page size…",
            Command::ExtractPictures => "Extract pictures…",
            _ => "Pictures to PDF…",
        }
    }

    /// The words of the Help menu's commands.
    fn help_words(self) -> &'static str {
        match self {
            Command::Help => "How to use Bear PDF",
            Command::Diagnostics => "Open diagnostics folder",
            Command::Updates => "Check for updates…",
            _ => "",
        }
    }

    /// The words of the commands about the page shown.
    fn setting_words(self) -> &'static str {
        match self {
            Command::Theme(egui::ThemePreference::Dark) => "Dark theme",
            Command::Theme(egui::ThemePreference::Light) => "Light theme",
            Command::Theme(egui::ThemePreference::System) => "Follow system theme",
            Command::FollowLinks => "Clickable links",
            _ => "Remember recent files",
        }
    }

    /// The words of the commands about how the file is shown.
    fn view_words(self) -> &'static str {
        match self {
            Command::ZoomIn => "Zoom in",
            Command::ZoomOut => "Zoom out",
            Command::ZoomReset => "Actual size",
            Command::ToggleSide => "Side panel",
            Command::RotateView => "Rotate view",
            Command::TwoPages => "Two pages side by side",
            Command::NextPage => "Next page",
            Command::PreviousPage => "Previous page",
            Command::FirstPage => "First page",
            Command::LastPage => "Last page",
            Command::GoToPage => "Go to page…",
            Command::FitWidth => "Fit width",
            Command::FitPage => "Fit page",
            Command::Search => "Search commands…",
            Command::ShortcutList => "Keyboard shortcuts",
            _ => "Full screen",
        }
    }

    fn page_words(self) -> &'static str {
        match self {
            Command::CloseOthers => "Close other tabs",
            Command::RotateLeft => "Rotate left",
            Command::RotateRight => "Rotate right",
            Command::DeletePages => "Delete pages…",
            Command::MoveEarlier => "Move page earlier",
            Command::MoveLater => "Move page later",
            Command::InsertFile => "Insert file…",
            Command::Split => "Split file…",
            Command::Recognise => "Recognise text (OCR)",
            Command::Reduce => "Reduce file size…",
            Command::Password => "Password…",
            Command::Compare => "Compare with…",
            Command::Batch => "Do to many files…",
            Command::Publish => "Publish flattened copy…",
            Command::ExportMarkups => "Export markup list…",
            Command::ExportPictures => "Export pages as pictures…",
            Command::ExportText => "Export text…",
            Command::Details => "Document details…",
            Command::Bookmark => "Bookmark this page…",
            _ => "",
        }
    }

    /// Whether words being typed on the page must be written before this is done.
    pub fn waits_for_typing(self) -> bool {
        !matches!(
            self,
            Command::Show(_)
                | Command::Use(_)
                | Command::Copy
                | Command::Find
                | Command::ZoomIn
                | Command::ZoomOut
                | Command::ZoomReset
                | Command::ToggleSide
                | Command::RotateView
                | Command::TwoPages
                | Command::NextPage
                | Command::PreviousPage
                | Command::FirstPage
                | Command::LastPage
                | Command::GoToPage
                | Command::FitWidth
                | Command::FitPage
                | Command::FullScreen
                | Command::Theme(_)
                | Command::FollowLinks
                | Command::RememberRecent
                | Command::Search
                | Command::ShortcutList
                | Command::Help
                | Command::Diagnostics
                | Command::Updates
                | Command::About
        )
    }

    /// Whether the command can be given while the help tab hides the file.
    pub fn works_over_help(self) -> bool {
        matches!(
            self,
            Command::Open
                | Command::Quit
                | Command::Batch
                | Command::FromPictures
                | Command::CloseTab
                | Command::ReopenTab
                | Command::Show(_)
                | Command::Use(_)
                | Command::FullScreen
                | Command::Theme(_)
                | Command::FollowLinks
                | Command::RememberRecent
                | Command::Search
                | Command::ShortcutList
                | Command::Help
                | Command::Diagnostics
                | Command::Updates
                | Command::About
        )
    }

    pub fn shortcut(self) -> Option<KeyboardShortcut> {
        KEYS.iter()
            .find(|k| k.0 == self)
            .map(|k| KeyboardShortcut::new(k.1, k.2))
    }
}
