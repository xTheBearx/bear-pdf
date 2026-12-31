//! Reads the words off pages that are pictures, and lays them under the picture as
//! invisible text, so that they can be found and copied.

use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};

use lopdf::Document;

use crate::appearance::{helvetica, hex, win_ansi};
use crate::pdf::{add_resource, draw_on_page, page_id};
use crate::render::Source;
use crate::{Error, Result, edit, text};

const DETECTION: &[u8] = include_bytes!("../../../assets/ocr/text-detection.onnx");
const RECOGNITION: &[u8] = include_bytes!("../../../assets/ocr/text-recognition.onnx");
/// Pixels per point at which pages are read, about 130 dots per inch. The models read
/// ordinary print best near this size; finer pictures made them drop letters.
const SCALE: f32 = 1.8;

/// Widths of Helvetica's characters from space to tilde, in thousandths of the size.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

struct Word {
    text: Vec<u8>,
    /// Left, top, width and height in view points.
    place: [f32; 4],
}

fn failed<E>(_: E) -> Error {
    Error::Refused("The text of this page could not be recognised.")
}

fn engine() -> Result<OcrEngine> {
    let model = |data| rten::Model::load_static_slice(data).map_err(failed);
    OcrEngine::new(OcrEngineParams {
        detection_model: Some(model(DETECTION)?),
        recognition_model: Some(model(RECOGNITION)?),
        ..Default::default()
    })
    .map_err(failed)
}

fn words_of(engine: &OcrEngine, source: &Source, page: usize) -> Result<Vec<Word>> {
    let picture = source.render(page, SCALE)?;
    let g = source.geometry(page)?;
    // The drawn size is rounded to whole pixels, and limited for very large pages.
    let (sx, sy) = (
        g.width / picture.width as f32,
        g.height / picture.height as f32,
    );
    let size = (picture.width as u32, picture.height as u32);
    let image = ImageSource::from_bytes(&picture.rgba, size).map_err(failed)?;
    let input = engine.prepare_input(image).map_err(failed)?;
    let found = engine.detect_words(&input).map_err(failed)?;
    let lines = engine.find_text_lines(&input, &found);
    let mut out = Vec::new();
    for line in engine
        .recognize_text(&input, &lines)
        .map_err(failed)?
        .into_iter()
        .flatten()
    {
        for word in line.words() {
            let rect = word.bounding_rect();
            let Ok(text) = win_ansi(&word.to_string()) else {
                continue;
            };
            out.push(Word {
                text,
                place: [
                    rect.left() as f32 * sx,
                    rect.top() as f32 * sy,
                    rect.width() as f32 * sx,
                    rect.height() as f32 * sy,
                ],
            });
        }
    }
    Ok(out)
}

/// How wide Helvetica writes `text` at size 1.
fn width_of(text: &[u8]) -> f32 {
    let one = |&b: &u8| {
        let i = (b as usize).wrapping_sub(32);
        f32::from(WIDTHS.get(i).copied().unwrap_or(556)) / 1000.0
    };
    text.iter().map(one).sum()
}

fn write(doc: &mut Document, source: &Source, page: usize, words: &[Word]) -> Result<()> {
    let id = page_id(doc, page)?;
    let font = helvetica(doc);
    let name = add_resource(doc, id, "Font", font.into())?;
    let mut commands = edit::as_seen(source, page)?;
    for word in words {
        let [x, y, w, h] = word.place;
        let natural = width_of(&word.text) * h;
        if natural <= 0.0 {
            continue;
        }
        // Text rendering mode 3 draws nothing; the width is stretched to cover the word.
        commands += &format!(
            "BT /{name} {h} Tf 3 Tr {} Tz 1 0 0 -1 {x} {} Tm {} Tj ET\n",
            100.0 * w / natural,
            y + h * 0.8,
            hex(&word.text)
        );
    }
    draw_on_page(doc, id, commands.into_bytes())
}

/// Adds the words of every page that has none. Refused if no page gained any.
pub fn recognise(doc: &mut Document, source: &Source) -> Result<()> {
    let engine = engine()?;
    let mut added = false;
    for page in 0..source.page_count() {
        if !text::letters(source, page)?.is_empty() {
            continue;
        }
        let words = words_of(&engine, source, page)?;
        if !words.is_empty() {
            write(doc, source, page, &words)?;
            added = true;
        }
    }
    if added {
        Ok(())
    } else {
        Err(Error::Refused(
            "No new text was found. Pages that already have text are left as they are.",
        ))
    }
}
