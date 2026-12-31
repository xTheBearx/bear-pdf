//! The dialogs for page numbers, watermarks, cropping and page size, each with a preview of
//! the page as it will be.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use bear_pdf_core::edit::{self, Edit};
use bear_pdf_core::history::Bytes;
use bear_pdf_core::render::Source;
use bear_pdf_core::stamping::{Form, Numbering, Place, Watermark};
use egui::{ColorImage, DragValue, RichText, Slider, TextEdit, TextureHandle, Ui, vec2};

use crate::app::App;
use crate::dialogs::Dialog;
use crate::sheets::Sheet;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum What {
    Numbers,
    Watermark,
    Crop,
    Size,
}

/// Paper sizes by name, in points.
const PAPER: [(&str, f32, f32); 5] = [
    ("A5", 420.0, 595.0),
    ("A4", 595.0, 842.0),
    ("A3", 842.0, 1191.0),
    ("Letter", 612.0, 792.0),
    ("Legal", 612.0, 1008.0),
];
const INKS: [(&str, [u8; 3]); 3] = [
    ("Red", [200, 30, 30]),
    ("Grey", [110, 110, 110]),
    ("Blue", [30, 70, 180]),
];
/// The height of the preview.
const TALL: f32 = 200.0;

type Drawn = Result<ColorImage, String>;

/// The picture in the dialog, and the one being drawn to take its place.
#[derive(Default)]
struct Preview {
    /// The change the picture shows, or is being drawn for.
    asked: String,
    coming: Option<Receiver<Drawn>>,
    shown: Option<Result<TextureHandle, String>>,
}

pub struct MarkForm {
    pub what: What,
    pages: usize,
    current: usize,
    chosen: Vec<usize>,
    chosen_only: bool,
    form: Form,
    place: Place,
    first: usize,
    number_size: f32,
    text: String,
    size: f32,
    percent: f32,
    diagonal: bool,
    ink: [u8; 3],
    /// Left, top, right and bottom, in millimetres.
    margins: [f32; 4],
    paper: usize,
    preview: Preview,
}

impl MarkForm {
    fn new(what: What, pages: usize, current: usize, chosen: Vec<usize>) -> Self {
        Self {
            what,
            pages,
            current,
            chosen,
            chosen_only: false,
            form: Form::Number,
            place: Place {
                top: false,
                side: 0,
            },
            first: 1,
            number_size: 10.0,
            text: "DRAFT".to_string(),
            size: 96.0,
            percent: 25.0,
            diagonal: true,
            ink: INKS[0].1,
            margins: [10.0; 4],
            paper: 1,
            preview: Preview::default(),
        }
    }

    fn targets(&self) -> Vec<usize> {
        if self.chosen_only {
            self.chosen.clone()
        } else {
            (0..self.pages).collect()
        }
    }

    /// The change asked for, on `pages`; numbering starts `skipped` pages along.
    fn edit_of(&self, pages: Vec<usize>, skipped: usize) -> Edit {
        match self.what {
            What::Numbers => Edit::PageNumbers(Numbering {
                pages,
                first: self.first + skipped,
                total: self.first + self.targets().len().saturating_sub(1),
                form: self.form,
                place: self.place,
                size: self.number_size,
            }),
            What::Watermark => Edit::Watermark(Watermark {
                pages,
                text: self.text.clone(),
                size: self.size,
                color: self.ink,
                opacity: self.percent / 100.0,
                angle: if self.diagonal { 45.0 } else { 0.0 },
            }),
            What::Crop => Edit::Crop {
                pages,
                margins: self.margins.map(|mm| mm * 72.0 / 25.4),
            },
            What::Size => {
                let (_, width, height) = PAPER[self.paper];
                Edit::PageSize {
                    pages,
                    width,
                    height,
                }
            }
        }
    }

    pub fn edit(&self) -> Edit {
        self.edit_of(self.targets(), 0)
    }

    pub fn title(&self) -> (&'static str, &'static str) {
        match self.what {
            What::Numbers => ("Page numbers", "The numbers become part of the pages."),
            What::Watermark => ("Watermark", "The words become part of the pages."),
            What::Crop => (
                "Crop pages",
                "What is cut off is only hidden and stays in the file. To remove it, redact it.",
            ),
            What::Size => (
                "Page size",
                "Each page is fitted, as large as it goes, on the new paper.",
            ),
        }
    }

    pub fn button(&self) -> &'static str {
        match self.what {
            What::Numbers => "Add numbers",
            What::Watermark => "Add watermark",
            What::Crop => "Crop",
            What::Size => "Change size",
        }
    }
}

fn numbers(ui: &mut Ui, f: &mut MarkForm) {
    ui.horizontal(|ui| {
        for form in [Form::Number, Form::OfAll, Form::Words] {
            ui.radio_value(&mut f.form, form, form.text(3, 9));
        }
    });
    ui.horizontal(|ui| {
        ui.radio_value(&mut f.place.top, true, "Top");
        ui.radio_value(&mut f.place.top, false, "Bottom");
        ui.separator();
        for (side, words) in [(-1, "Left"), (0, "Middle"), (1, "Right")] {
            ui.radio_value(&mut f.place.side, side, words);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Start at");
        ui.add(DragValue::new(&mut f.first).range(1..=99999));
        ui.label("Size");
        ui.add(DragValue::new(&mut f.number_size).range(6.0..=48.0));
    });
}

fn watermark(ui: &mut Ui, f: &mut MarkForm) {
    ui.add(TextEdit::singleline(&mut f.text).desired_width(f32::INFINITY));
    ui.horizontal(|ui| {
        for (words, ink) in INKS {
            ui.radio_value(&mut f.ink, ink, words);
        }
        ui.separator();
        ui.radio_value(&mut f.diagonal, true, "Diagonal");
        ui.radio_value(&mut f.diagonal, false, "Level");
    });
    ui.horizontal(|ui| {
        ui.label("Size");
        ui.add(DragValue::new(&mut f.size).range(8.0..=300.0));
        ui.label("Strength");
        ui.add(Slider::new(&mut f.percent, 5.0..=100.0).suffix(" %"));
    });
}

fn crop(ui: &mut Ui, f: &mut MarkForm) {
    ui.horizontal(|ui| {
        for (words, margin) in ["Left", "Top", "Right", "Bottom"]
            .iter()
            .zip(&mut f.margins)
        {
            ui.label(*words);
            ui.add(DragValue::new(margin).range(0.0..=1000.0));
        }
    });
    ui.label(RichText::new("Margins to cut off, in millimetres.").weak());
}

fn size(ui: &mut Ui, f: &mut MarkForm) {
    ui.horizontal(|ui| {
        for (index, (name, ..)) in PAPER.iter().enumerate() {
            ui.radio_value(&mut f.paper, index, *name);
        }
    });
}

/// Draws one page with the change made to it.
fn draw(bytes: &Bytes, page: usize, change: &Edit) -> Result<ColorImage, String> {
    let one = edit::extract(bytes, &[page]).map_err(|e| e.to_string())?;
    let changed = edit::apply(&one.into(), change).map_err(|e| e.to_string())?;
    let source = Source::new(changed.into()).map_err(|e| e.to_string())?;
    let g = source.geometry(0).map_err(|e| e.to_string())?;
    // Twice the size shown, to be sharp on fine screens.
    let scale = 2.0 * TALL / g.width.max(g.height).max(1.0);
    let drawn = source.render(0, scale).map_err(|e| e.to_string())?;
    let size = [drawn.width, drawn.height];
    Ok(ColorImage::from_rgba_unmultiplied(size, &drawn.rgba))
}

fn preview(app: &App, ui: &mut Ui, f: &mut MarkForm) {
    let Some(tab) = app.tab() else {
        return;
    };
    let targets = f.targets();
    let at = targets.iter().position(|&p| p == f.current).unwrap_or(0);
    let Some(&page) = targets.get(at) else {
        return;
    };
    let change = f.edit_of(vec![0], at);
    let key = format!("{page} {change:?}");
    if key != f.preview.asked && f.preview.coming.is_none() {
        let (send, receive) = channel();
        let (bytes, ctx) = (tab.history.current().clone(), ui.ctx().clone());
        std::thread::spawn(move || {
            // The dialog may have closed meanwhile: there is then nobody to tell.
            let _ = send.send(draw(&bytes, page, &change));
            ctx.request_repaint();
        });
        f.preview.asked = key;
        f.preview.coming = Some(receive);
    }
    match f.preview.coming.as_ref().map(Receiver::try_recv) {
        Some(Ok(drawn)) => {
            let load = |image| ui.ctx().load_texture("preview", image, Default::default());
            f.preview.shown = Some(drawn.map(load));
            f.preview.coming = None;
        }
        Some(Err(TryRecvError::Disconnected)) => f.preview.coming = None,
        _ => {}
    }
    let area = vec2(ui.available_width(), TALL);
    ui.allocate_ui_with_layout(area, egui::Layout::top_down(egui::Align::Center), |ui| {
        ui.set_min_size(area);
        match &f.preview.shown {
            Some(Ok(texture)) => {
                let size = texture.resolution_vec2();
                let fit = (TALL / size.y).min(area.x / size.x);
                ui.image((texture.id(), size * fit));
            }
            Some(Err(why)) => {
                ui.weak(why);
            }
            None => {
                ui.weak("Drawing the preview…");
            }
        }
    });
}

pub fn body(app: &App, ui: &mut Ui, f: &mut MarkForm) {
    match f.what {
        What::Numbers => numbers(ui, f),
        What::Watermark => watermark(ui, f),
        What::Crop => crop(ui, f),
        What::Size => size(ui, f),
    }
    ui.horizontal(|ui| {
        ui.radio_value(&mut f.chosen_only, false, "All pages");
        let words = match f.chosen.as_slice() {
            [page] => format!("Page {}", page + 1),
            pages => format!("The {} chosen pages", pages.len()),
        };
        ui.radio_value(&mut f.chosen_only, true, words);
    });
    ui.add_space(6.0);
    preview(app, ui, f);
}

impl App {
    pub(crate) fn mark_dialog(&mut self, what: What) {
        let chosen = self.target_pages();
        if let Some(tab) = self.tab() {
            let form = MarkForm::new(what, tab.info.pages.len(), tab.page, chosen);
            self.dialog = Some(Dialog::Form(Sheet::Mark(Box::new(form))));
        }
    }
}
