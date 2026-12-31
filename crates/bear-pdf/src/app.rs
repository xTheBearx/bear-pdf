//! The program's state and what happens to it: commands run and finished jobs taken in.

use std::path::PathBuf;

use bear_pdf_core::edit::Edit;

use crate::command::{Command, KEYS};
use crate::diagnostics;
use crate::dialogs::Dialog;
use crate::find::Find;
use crate::helpview::{self, Help};
use crate::jobs::{Done, Jobs, Pick};
use crate::keys::Keys;
use crate::progress::Watch;
use crate::recent::Recent;
use crate::redline::{BLUE, GREEN, RED, Redline, Signer};
use crate::render_cache::RenderCache;
use crate::search::Search;
use crate::sheets::BatchForm;
use crate::tab::Tab;
use crate::theme::Theme;
use crate::tools::{Tool, ToolState, View};
use crate::updates::{self, Updates};
use crate::viewing::{self, PageBox};
use crate::{bars, canvas, dialogs, menu, organize, print, props, recovery, search, side};
use crate::{pick, start, typing};

#[derive(Clone, Copy, PartialEq)]
pub enum SideTab {
    Pages,
    Contents,
    Notes,
    Changes,
}

pub struct App {
    pub theme: Theme,
    pub theme_choice: egui::ThemePreference,
    /// Off until the person turns it on.
    pub follow_links: bool,
    pub tabs: Vec<Tab>,
    pub active: usize,
    closed: Vec<PathBuf>,
    pub recent: Recent,
    pub view: View,
    /// Pages are shown two side by side.
    pub two_up: bool,
    pub tools: ToolState,
    pub jobs: Jobs,
    pub pictures: RenderCache,
    pub dialog: Option<Dialog>,
    /// What is going on, in words, for the status bar.
    pub message: String,
    /// What was last written, with the message said about it.
    pub written: Option<(String, PathBuf)>,
    /// Long work under way.
    pub work: Vec<Watch>,
    pub find: Find,
    pub search: Option<Search>,
    pub page_box: PageBox,
    pub side_tab: SideTab,
    pub side_open: bool,
    /// What is typed in each form field, by its object.
    pub typed: std::collections::HashMap<(u64, (u32, u16)), String>,
    pub(crate) next_tab: u64,
    pub quitting: bool,
    /// Files waiting for their password: the file and any recovered copy of it.
    pub locked: Vec<(PathBuf, Option<PathBuf>, bool)>,
    pub batch: BatchForm,
    /// The pictures chosen to make a file from.
    pub from_pictures: Vec<PathBuf>,
    pub signer: Signer,
    /// The address that stamps certificate signatures with the time; empty for none.
    pub time_server: String,
    /// The keys found to sign with, and where to look.
    pub keys: Keys,
    pub redline: Redline,
    pub help: Help,
    pub updates: Option<Updates>,
}

impl App {
    pub fn new(creation: &eframe::CreationContext, files: Vec<PathBuf>) -> Self {
        let ctx = creation.egui_ctx.clone();
        let theme = Theme::install(&ctx);
        let stored = |key: &str| creation.storage.and_then(|s| s.get_string(key));
        let theme_choice = match stored("theme").as_deref() {
            Some("dark") => egui::ThemePreference::Dark,
            Some("light") => egui::ThemePreference::Light,
            _ => egui::ThemePreference::System,
        };
        ctx.set_theme(theme_choice);
        #[cfg(target_os = "macos")]
        crate::macos::ready(&ctx);
        let app = Self {
            theme,
            theme_choice,
            follow_links: stored("links").as_deref() == Some("on"),
            tabs: Vec::new(),
            active: 0,
            closed: Vec::new(),
            recent: Recent::read(
                stored("recent-on").as_deref() != Some("off"),
                stored("recent").as_deref(),
            ),
            view: View::Read,
            tools: ToolState::default(),
            jobs: Jobs::new(ctx.clone()),
            pictures: RenderCache::new(ctx),
            dialog: dialogs::Dialog::recovery(recovery::left_over()),
            message: "Ready".to_string(),
            written: None,
            work: Vec::new(),
            find: Find::default(),
            search: None,
            page_box: PageBox::default(),
            side_tab: SideTab::Pages,
            side_open: stored("side").as_deref() != Some("closed"),
            two_up: stored("two-up").as_deref() == Some("yes"),
            typed: Default::default(),
            next_tab: 1,
            quitting: false,
            locked: Vec::new(),
            batch: BatchForm::default(),
            from_pictures: Vec::new(),
            time_server: stored("time-server").unwrap_or_default(),
            keys: Keys::new(stored("card-driver").unwrap_or_default()),
            signer: Signer {
                name: stored("signer-name").unwrap_or_default(),
                role: stored("signer-role").unwrap_or_default(),
            },
            redline: Redline::default(),
            help: Help::default(),
            updates: None,
        };
        for file in files {
            app.jobs.read(file, None);
        }
        app
    }

    pub fn tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    pub fn choose_tab(&mut self, index: usize) {
        self.help.shown = false;
        if index != self.active && typing::commit(self) {
            self.active = index;
            self.tools.clear();
            self.find.forget();
        }
    }

    /// Whether the open file can be changed now.
    pub fn can_change(&self) -> bool {
        self.tab()
            .is_some_and(|t| !t.busy && t.info.locked.is_none())
    }

    pub fn apply(&mut self, edit: Edit) {
        // Any other change may renumber the marks, so the chosen one is let go.
        if !pick::keeps_numbering(&edit) {
            self.tools.picked = None;
        }
        if !self.can_change() {
            let why = self.tab().and_then(|t| t.info.locked.clone());
            self.message = why.unwrap_or_else(|| "Still working on the last change".to_string());
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        // Signing adds to a signed file; any other change spoils what was signed.
        let spoils = !matches!(edit, Edit::Sign { .. }) && !tab.info.signatures.is_empty();
        if spoils && !tab.may_break {
            self.dialog = Some(Dialog::BreakSignature(tab.id, edit));
            return;
        }
        tab.busy = true;
        self.message = "◐ Working…".to_string();
        let base = tab.history.current().clone();
        let password = tab.password.clone();
        let (id, path) = (tab.id, tab.path.clone());
        let watch = matches!(edit, Edit::Recognise)
            .then(|| self.watch(self.jobs.ctx(), "Recognising text", "page"));
        self.jobs.change(id, path, base, edit, password, watch);
    }

    /// The pages a page command acts on: those chosen in the Pages view, else the one shown.
    pub fn target_pages(&self) -> Vec<usize> {
        match self.tab() {
            Some(t) if self.view == View::Pages && !t.chosen_pages.is_empty() => {
                t.chosen_pages.clone()
            }
            Some(t) => vec![t.page],
            None => Vec::new(),
        }
    }

    pub fn enabled(&self, command: Command) -> bool {
        use Command as C;
        let tab = self.tab();
        if self.help.shown && !command.works_over_help() {
            return false;
        }
        match command {
            C::Open | C::Quit | C::Theme(_) | C::FollowLinks | C::Batch | C::FromPictures => true,
            C::RememberRecent | C::FullScreen => true,
            C::Help | C::Diagnostics | C::Updates | C::About | C::Search | C::ShortcutList => true,
            C::CloseOthers => self.tabs.len() > 1,
            C::ToggleSide | C::TwoPages | C::Show(_) | C::Use(_) => true,
            C::Copy => self.tools.selection.is_some(),
            C::ReopenTab => !self.closed.is_empty(),
            C::Undo => tab.is_some_and(|t| !t.busy && t.history.can_undo()),
            C::Redo => tab.is_some_and(|t| !t.busy && t.history.can_redo()),
            C::RotateLeft | C::RotateRight | C::InsertFile | C::Bookmark => self.can_change(),
            C::Recognise | C::Reduce | C::PageNumbers | C::Watermark | C::Crop | C::PageSize => {
                self.can_change()
            }
            C::DeletePages => {
                self.can_change()
                    && tab.is_some_and(|t| self.target_pages().len() < t.info.pages.len())
            }
            C::MoveEarlier => self.can_change() && tab.is_some_and(|t| t.page > 0),
            C::MoveLater => {
                self.can_change() && tab.is_some_and(|t| t.page + 1 < t.info.pages.len())
            }
            _ => tab.is_some(),
        }
    }

    /// Puts the selected words on the clipboard.
    fn copy(&mut self, ctx: &egui::Context) {
        if let Some(selection) = &self.tools.selection {
            ctx.copy_text(selection.text.clone());
            self.message = "✓ Copied".to_string();
        }
    }

    pub fn run(&mut self, ctx: &egui::Context, command: Command) {
        use Command as C;
        // The words go into the file first; the command is then asked for again.
        if command.waits_for_typing() && self.hold_for_typing() {
            return;
        }
        if !self.enabled(command) || viewing::run(self, ctx, command) {
            return;
        }
        match command {
            C::Open => self.jobs.pick(Pick::Open),
            C::Save => self.save(),
            C::SaveAs => {
                if let Some(t) = self.tab() {
                    self.jobs.pick_save(t.id, t.name());
                }
            }
            C::Extract => self.extract(),
            C::Print => self.print(),
            C::CloseTab => self.close_front(),
            C::ReopenTab => {
                if let Some(path) = self.closed.pop() {
                    self.jobs.read(path, None);
                }
            }
            C::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            C::Undo => self.step_history(false),
            C::Redo => self.step_history(true),
            C::Show(view) => self.show(view),
            C::Use(tool) => self.use_tool(tool),
            C::ToggleSide => self.side_open = !self.side_open,
            _ => self.run_other(ctx, command),
        }
    }

    /// Closes what is in front: the help, or else the file.
    fn close_front(&mut self) {
        if self.help.shown {
            self.close_help();
        } else {
            self.ask_close(self.active);
        }
    }

    /// Closes every other tab that has nothing to lose.
    fn close_others(&mut self) {
        let Some(keep) = self.tab().map(|t| t.id) else {
            return;
        };
        for index in (0..self.tabs.len()).rev() {
            if self.tabs[index].id != keep && !self.tabs[index].history.is_unsaved() {
                self.close(index);
            }
        }
        if self.tabs.len() > 1 {
            self.message = "Tabs with unsaved changes stay open".to_string();
        }
    }

    fn run_other(&mut self, ctx: &egui::Context, command: Command) {
        use Command as C;
        match command {
            C::Theme(choice) => {
                self.theme_choice = choice;
                ctx.set_theme(choice);
            }
            C::FollowLinks => self.follow_links = !self.follow_links,
            C::RememberRecent => self.recent.switch(),
            C::Help => self.open_help(),
            C::Diagnostics | C::Updates => self.run_help(ctx, command),
            C::Copy => self.copy(ctx),
            C::Find => self.find.focus = true,
            C::Publish => self.publish(),
            C::ExportMarkups | C::ExportPictures | C::ExportText | C::Details => {
                self.run_export(command)
            }
            C::PageNumbers | C::Watermark | C::Crop | C::PageSize => self.run_marking(command),
            C::Bookmark => self.bookmark_dialog(None),
            C::ExtractPictures => self.take_pictures(),
            C::FromPictures => self.pictures_dialog(),
            C::Recognise | C::Reduce | C::Password | C::Compare | C::Batch => {
                self.run_extra(command)
            }
            C::About => self.dialog = Some(Dialog::About),
            C::Search => self.search = Some(Search::default()),
            C::ShortcutList => {
                self.open_help();
                self.help.show_keys();
            }
            C::CloseOthers => self.close_others(),
            _ => self.run_page_command(command),
        }
    }

    /// The Help menu's commands that reach outside the window.
    fn run_help(&mut self, ctx: &egui::Context, command: Command) {
        if command == Command::Updates {
            self.updates = Some(Updates::new(ctx));
        } else if diagnostics::open().is_err() {
            self.message = "× The folder could not be opened".to_string();
        }
    }

    fn run_page_command(&mut self, command: Command) {
        use Command as C;
        let pages = self.target_pages();
        let Some(tab) = self.tab_mut() else {
            return;
        };
        let page = tab.page;
        match command {
            C::RotateLeft => self.apply(Edit::Rotate {
                pages,
                degrees: -90,
            }),
            C::RotateRight => self.apply(Edit::Rotate { pages, degrees: 90 }),
            C::DeletePages => self.dialog = Some(Dialog::ConfirmDelete(pages)),
            C::MoveEarlier | C::MoveLater => {
                let to = if command == C::MoveEarlier {
                    page - 1
                } else {
                    page + 1
                };
                tab.page = to;
                tab.chosen_pages = vec![to];
                self.apply(Edit::MovePage { from: page, to });
            }
            C::InsertFile => self.jobs.pick(Pick::InsertFile),
            C::Split => self.split_dialog(),
            _ => {}
        }
    }

    /// Shows the help tab over the file, opening it first if need be.
    pub fn open_help(&mut self) {
        if typing::commit(self) {
            self.tools.picked = None;
            self.help.open = true;
            self.help.shown = true;
        }
    }

    pub fn close_help(&mut self) {
        self.help.open = false;
        self.help.shown = false;
    }

    pub fn show(&mut self, view: View) {
        // Words being typed go into the file before the page changes.
        if !typing::commit(self) {
            return;
        }
        self.help.shown = false;
        self.view = view;
        self.tools.clear();
        self.redline.calibrating = false;
        if let Some(&first) = view.tools().first() {
            self.take_up(first);
        }
    }

    /// Takes a tool in hand, in the Redline view with the colour its marks usually have.
    fn take_up(&mut self, tool: Tool) {
        if self.view == View::Redline && self.tools.tool != tool {
            self.tools.color = match tool {
                Tool::Strike => GREEN,
                Tool::Comment => BLUE,
                _ => RED,
            };
        }
        self.tools.take_up(tool);
    }

    fn use_tool(&mut self, tool: Tool) {
        let home = View::ALL.into_iter().find(|v| v.tools().contains(&tool));
        // A tool that several views share stays in the view it was chosen in.
        if let Some(view) = home
            && !self.view.tools().contains(&tool)
        {
            self.show(view);
        }
        self.take_up(tool);
        if tool == Tool::Certify && self.tools.certificate.is_none() {
            self.jobs.pick(Pick::Certificate);
        }
        if tool == Tool::Image {
            self.jobs.pick(Pick::Picture);
        }
    }

    fn step_history(&mut self, forward: bool) {
        self.tools.clear();
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        if forward {
            tab.history.redo();
        } else {
            tab.history.undo();
        }
        tab.busy = true;
        if tab.history.is_unsaved() {
            let password = tab.password.as_ref();
            if let Err(e) = recovery::keep(&tab.path, tab.history.current(), password) {
                self.message = format!("× No recovery copy could be written: {e}");
            }
        } else {
            recovery::drop_copy(&tab.path);
        }
        self.jobs.reread(tab.id, tab.history.current().clone());
    }

    fn save(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let bytes = tab.history.current().clone();
            self.message = "◐ Saving…".to_string();
            self.jobs
                .save(tab.id, tab.path.clone(), bytes, tab.password.clone());
        }
    }

    fn extract(&mut self) {
        let pages = self.target_pages();
        if let Some(tab) = self.tab() {
            let stem = tab.name().trim_end_matches(".pdf").to_string();
            let bytes = tab.history.current().clone();
            self.jobs
                .pick_export(bytes, pages, format!("{stem}-pages.pdf"));
        }
    }

    fn print(&mut self) {
        if let Some(tab) = self.tabs.get(self.active) {
            let bytes = tab.history.current().clone();
            self.message = "◐ Printing…".to_string();
            self.jobs.spawn(move || Done::Printed(print::print(bytes)));
        }
    }

    /// If words are being typed, writes them and says to ask again.
    fn hold_for_typing(&mut self) -> bool {
        let Some(typed) = self.tools.typing.as_ref() else {
            return false;
        };
        if typed.text.trim().is_empty() {
            self.tools.typing = None;
            return false;
        }
        if typing::commit(self) {
            self.message = "Your words were placed on the page: choose that again".to_string();
        }
        true
    }

    pub fn ask_close(&mut self, index: usize) {
        if self.hold_for_typing() {
            return;
        }
        match self.tabs.get(index) {
            Some(t) if t.history.is_unsaved() => self.dialog = Some(Dialog::ConfirmClose(t.id)),
            Some(_) => self.close(index),
            None => {}
        }
    }

    /// Closes a tab, giving up what was not saved.
    pub fn close(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(index);
        self.recent.leave(&tab.path, tab.page, tab.info.pages.len());
        // Only this tab's own unsaved work is given up: a copy kept from an earlier run stays.
        if tab.history.is_unsaved() {
            recovery::drop_copy(&tab.path);
        }
        self.pictures.forget(tab.id);
        self.closed.push(tab.path);
        if self.active > index || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.tools.clear();
        self.find.forget();
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let pressed: Vec<Command> = ctx.input_mut(|input| {
            KEYS.iter()
                .filter(|(command, modifiers, key)| {
                    // While typing, the text field keeps its own keys.
                    let text_key =
                        matches!(command, Command::Undo | Command::Redo) || modifiers.is_none();
                    !(typing && text_key) && input.consume_key(*modifiers, *key)
                })
                .map(|k| k.0)
                .collect()
        });
        for command in pressed {
            self.run(ctx, command);
        }
        let copy = !typing && ctx.input(|i| i.events.contains(&egui::Event::Copy));
        // The file is hidden behind the help, so no key may act on it.
        if self.help.shown {
            if !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.close_help();
            }
            return;
        }
        if copy {
            self.copy(ctx);
        }
        let delete = |i: &egui::InputState| {
            i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)
        };
        if !typing && self.tools.picked.is_some() && ctx.input(delete) {
            pick::delete(self);
        }
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            viewing::set_full_screen(ctx, false);
            self.tools.clear();
            self.find.hits.clear();
        }
    }

    /// Files dropped on the window, and closing it with unsaved work.
    fn window_events(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "macos")]
        for path in crate::macos::take() {
            self.jobs.read(path, None);
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            self.jobs.read(path, None);
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.hold_for_typing() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        let unsaved = self.tabs.iter().any(|t| t.history.is_unsaved());
        if ctx.input(|i| i.viewport().close_requested()) && unsaved && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dialog = Some(Dialog::ConfirmQuit);
        }
        if self.quitting && !unsaved {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The panels at the sides and the pages of the file.
    fn show_file(&mut self, ui: &mut egui::Ui) {
        // Full screen is for the pages: the panels beside them stay away.
        let full = viewing::is_full_screen(ui.ctx());
        if self.view != View::Pages && !full {
            side::show(self, ui);
            props::show(self, ui);
        }
        let window = self.theme.palette(ui.ctx()).window;
        let fill = egui::Frame::new().fill(window);
        egui::CentralPanel::default().frame(fill).show(ui, |ui| {
            if self.tab().is_none() {
                start::show(self, ui);
            } else if self.view == View::Pages {
                organize::show(self, ui);
            } else {
                canvas::show(self, ui);
            }
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        for done in self.jobs.take() {
            self.take_done(done);
        }
        self.window_events(&ctx);
        if self.dialog.is_none() && self.updates.is_none() && self.search.is_none() {
            self.keys(&ctx);
        }
        if !viewing::is_full_screen(&ctx) {
            menu::show(self, ui);
            bars::views(self, ui);
            // The view's own tools stand right under the views, above the open files.
            if !self.help.shown {
                bars::page_bar(self, ui);
            }
            bars::tabs(self, ui);
        }
        bars::status(self, ui);
        if self.help.shown {
            helpview::show(self, ui);
        } else {
            self.show_file(ui);
        }
        self.ask_password();
        dialogs::show(self, &ctx);
        updates::show(self, &ctx);
        search::show(self, &ctx);
        self.pictures.end_frame(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let theme = match self.theme_choice {
            egui::ThemePreference::Dark => "dark",
            egui::ThemePreference::Light => "light",
            egui::ThemePreference::System => "system",
        };
        storage.set_string("theme", theme.to_string());
        let links = if self.follow_links { "on" } else { "off" };
        storage.set_string("links", links.to_string());
        for tab in &self.tabs {
            self.recent.leave(&tab.path, tab.page, tab.info.pages.len());
        }
        let on = if self.recent.on { "on" } else { "off" };
        storage.set_string("recent-on", on.to_string());
        storage.set_string("recent", self.recent.stored());
        let side = if self.side_open { "open" } else { "closed" };
        let two_up = if self.two_up { "yes" } else { "no" };
        storage.set_string("two-up", two_up.to_string());
        storage.set_string("side", side.to_string());
        storage.set_string("time-server", self.time_server.clone());
        storage.set_string("card-driver", self.keys.places.driver.clone());
        storage.set_string("signer-name", self.signer.name.clone());
        storage.set_string("signer-role", self.signer.role.clone());
    }
}
