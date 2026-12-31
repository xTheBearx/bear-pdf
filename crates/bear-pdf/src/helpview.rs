//! The help tab: its contents and search at the left, the chosen topic beside them.

use egui::text::LayoutJob;
use egui::{Color32, FontId, Frame, Margin, RichText, TextFormat, Ui, vec2};

use crate::app::App;
use crate::command::CMD;
use crate::help::{self, Block, Style, Topic};
use crate::theme::{Palette, semibold};

/// What the help tab remembers.
#[derive(Default)]
pub struct Help {
    pub open: bool,
    pub shown: bool,
    topic: usize,
    search: String,
    /// How much larger than usual the text is, as a part more or less: 0 is as usual.
    larger: f32,
}

impl Help {
    /// Turns to the last topic, which lists every key.
    pub fn show_keys(&mut self) {
        self.search.clear();
        self.topic = help::topics(help::TEXT).len().saturating_sub(1);
    }
}

const BODY: f32 = 12.0;

fn line(ui: &mut Ui, p: &Palette, size: f32, text: &str) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    for (style, words) in help::pieces(text) {
        let (font, color, background) = match style {
            Style::Plain => (FontId::proportional(size), p.text, Color32::TRANSPARENT),
            Style::Bold => (semibold(size), p.text, Color32::TRANSPARENT),
            Style::Key => (FontId::monospace(size), p.text, p.chrome),
        };
        let format = TextFormat {
            font_id: font,
            color,
            background,
            ..Default::default()
        };
        let words = match style {
            Style::Key => words.replace("Ctrl+", CMD),
            _ => words.to_string(),
        };
        job.append(&words, 0.0, format);
    }
    // Said outright, as a table would otherwise let a long cell run off the edge.
    ui.add(egui::Label::new(job).wrap());
}

/// Two columns: what is wanted, and how. The column names say nothing that the rows do not,
/// so they are left out.
fn table(ui: &mut Ui, p: &Palette, size: f32, rows: &[Vec<String>]) {
    let left = ui.available_width() * 0.35;
    for (n, row) in rows.iter().skip(1).enumerate() {
        // Kept for the stripe, whose height is known only once the row is drawn.
        let behind = ui.painter().add(egui::Shape::Noop);
        let drawn = ui.horizontal_top(|ui| {
            for (column, cell) in row.iter().enumerate() {
                let width = if column == 0 {
                    left
                } else {
                    ui.available_width()
                };
                ui.allocate_ui(vec2(width, size), |ui| {
                    ui.set_width(width);
                    line(ui, p, size, cell);
                });
            }
        });
        if n % 2 == 1 {
            let stripe = egui::Shape::rect_filled(drawn.response.rect.expand(2.0), 0.0, p.chrome);
            ui.painter().set(behind, stripe);
        }
    }
}

fn topic_page(ui: &mut Ui, p: &Palette, zoom: f32, topic: &Topic) {
    let size = BODY * zoom;
    ui.label(RichText::new(&topic.title).font(semibold(20.0 * zoom)));
    for block in &topic.blocks {
        ui.add_space(6.0);
        match block {
            Block::Heading(title) => {
                ui.add_space(8.0);
                ui.label(RichText::new(title).font(semibold(size)));
            }
            Block::Words(words) => line(ui, p, size, words),
            Block::Item(mark, words) => {
                ui.horizontal_top(|ui| {
                    let mark = egui::Label::new(RichText::new(mark).size(size));
                    ui.add_sized(vec2(18.0, 18.0) * zoom, mark);
                    ui.vertical(|ui| line(ui, p, size, words));
                });
            }
            Block::Table(rows) => table(ui, p, size, rows),
        }
    }
}

/// Ctrl and the wheel over the text make it larger or smaller, as they do the pages.
fn wheel(help: &mut Help, ui: &Ui) -> f32 {
    let delta = ui.input(|i| i.zoom_delta());
    if delta != 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
        help.larger = ((1.0 + help.larger) * delta).clamp(0.75, 3.0) - 1.0;
    }
    1.0 + help.larger
}

/// The search field and the topics that hold what is typed in it.
fn contents(help: &mut Help, ui: &mut Ui, topics: &[Topic]) {
    let field = egui::TextEdit::singleline(&mut help.search)
        .hint_text("Search help")
        .desired_width(f32::INFINITY);
    ui.add(field);
    ui.add_space(8.0);
    let found: Vec<usize> = (0..topics.len())
        .filter(|&i| topics[i].has(&help.search))
        .collect();
    if found.is_empty() {
        ui.weak("No topic has these words.");
        return;
    }
    if !found.contains(&help.topic) {
        help.topic = found[0];
    }
    let list = egui::ScrollArea::vertical().auto_shrink(false);
    list.show(ui, |ui| {
        // Each row is as wide as the list, to click and to light up.
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
            for i in found {
                let on = i == help.topic;
                if ui.selectable_label(on, &topics[i].title).clicked() {
                    help.topic = i;
                }
            }
        });
    });
}

/// Draws the help tab in place of the file.
pub fn show(app: &mut App, ui: &mut Ui) {
    let p = app.theme.palette(ui.ctx());
    let topics = help::topics(help::TEXT);
    let margin = Margin::symmetric(12, 10);
    egui::Panel::left("help contents")
        .exact_size(260.0)
        .frame(Frame::new().fill(p.panel).inner_margin(margin))
        .show(ui, |ui| contents(&mut app.help, ui, &topics));
    let fill = Frame::new()
        .fill(p.window)
        .inner_margin(Margin::symmetric(48, 24));
    egui::CentralPanel::default().frame(fill).show(ui, |ui| {
        let zoom = wheel(&mut app.help, ui);
        // Each topic starts at its top.
        let page = egui::ScrollArea::vertical().id_salt(app.help.topic);
        page.auto_shrink(false).show(ui, |ui| {
            // Never wider than the window, so that large text wraps inside it.
            ui.set_max_width(ui.available_width().min(760.0 * zoom));
            if let Some(topic) = topics.get(app.help.topic) {
                topic_page(ui, &p, zoom, topic);
            }
        });
    });
}
