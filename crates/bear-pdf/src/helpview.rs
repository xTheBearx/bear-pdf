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
}

impl Help {
    /// Turns to the last topic, which lists every key.
    pub fn show_keys(&mut self) {
        self.search.clear();
        self.topic = help::topics(help::TEXT).len().saturating_sub(1);
    }
}

const BODY: f32 = 12.0;

fn line(ui: &mut Ui, p: &Palette, text: &str) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    for (style, words) in help::pieces(text) {
        let (font, color, background) = match style {
            Style::Plain => (FontId::proportional(BODY), p.text, Color32::TRANSPARENT),
            Style::Bold => (semibold(BODY), p.text, Color32::TRANSPARENT),
            Style::Key => (FontId::monospace(BODY), p.text, p.chrome),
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
    ui.label(job);
}

fn table(ui: &mut Ui, p: &Palette, name: usize, rows: &[Vec<String>]) {
    let left = ui.available_width() * 0.35;
    egui::Grid::new(("help table", name))
        .striped(true)
        .min_col_width(left)
        .spacing(vec2(16.0, 6.0))
        .show(ui, |ui| {
            // The column names say nothing that the rows do not.
            for row in rows.iter().skip(1) {
                for cell in row {
                    line(ui, p, cell);
                }
                ui.end_row();
            }
        });
}

fn topic_page(ui: &mut Ui, p: &Palette, topic: &Topic) {
    ui.label(RichText::new(&topic.title).font(semibold(20.0)));
    for (i, block) in topic.blocks.iter().enumerate() {
        ui.add_space(6.0);
        match block {
            Block::Heading(title) => {
                ui.add_space(8.0);
                ui.label(RichText::new(title).font(semibold(BODY)));
            }
            Block::Words(words) => line(ui, p, words),
            Block::Item(mark, words) => {
                ui.horizontal_top(|ui| {
                    ui.add_sized(vec2(18.0, 18.0), egui::Label::new(mark));
                    ui.vertical(|ui| line(ui, p, words));
                });
            }
            Block::Table(rows) => table(ui, p, i, rows),
        }
    }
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
        // Each topic starts at its top.
        let page = egui::ScrollArea::vertical().id_salt(app.help.topic);
        page.auto_shrink(false).show(ui, |ui| {
            ui.set_max_width(760.0);
            if let Some(topic) = topics.get(app.help.topic) {
                topic_page(ui, &p, topic);
            }
        });
    });
}
