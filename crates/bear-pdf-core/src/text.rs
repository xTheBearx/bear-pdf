//! Finds the words on a page and where they are, for search, highlighting and text editing.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask, interpret_page,
};
use hayro::kurbo::{Affine, BezPath, Point as KPoint, Rect as KRect};

use crate::geometry::{PageGeometry, Point, Rect};
use crate::render::Source;
use crate::{Error, Result};

/// One drawn letter.
#[derive(Debug, Clone)]
pub struct Letter {
    pub text: String,
    pub rect: Rect,
    /// Its place in drawing order; `None` for a space that is only a gap in the file.
    pub glyph: Option<usize>,
}

/// Letters that stand together on one line.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub letters: Vec<Letter>,
}

impl Line {
    pub fn text(&self) -> String {
        self.letters.iter().map(|l| l.text.as_str()).collect()
    }

    pub fn rect(&self) -> Rect {
        self.rects(0, self.letters.len())
    }

    /// The box round the letters `from..to`.
    fn rects(&self, from: usize, to: usize) -> Rect {
        let mut letters = self.letters[from..to].iter();
        let first = letters.next().map(|l| l.rect).unwrap_or_default();
        letters.fold(first, |all, l| all.union(&l.rect))
    }
}

#[derive(Default)]
struct Collector {
    letters: Vec<Letter>,
}

impl<'a> Device<'a> for Collector {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => "\u{fffd}".to_string(),
            };
            let advance = match &**glyph {
                Glyph::Outline(g) => g.advance_width(),
                Glyph::Type3(g) => g.advance_width(),
            };
            let place = props.transform * glyph.transform();
            let rect = glyph_box(place, advance.unwrap_or(500.0) as f64);
            let glyph = Some(self.letters.len());
            self.letters.push(Letter { text, rect, glyph });
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The box of a glyph, from a little under its baseline to its usual height.
fn glyph_box(place: Affine, advance: f64) -> Rect {
    let corner = |x, y| {
        let p = place * KPoint::new(x, y);
        Point::new(p.x as f32, p.y as f32)
    };
    Rect::from_corners(corner(0.0, -200.0), corner(advance, 800.0))
}

/// The letters drawn by the page's own content, in drawing order.
pub fn letters(source: &Source, page: usize) -> Result<Vec<Letter>> {
    let found = source.pdf.pages().get(page);
    let found = found.ok_or(Error::NoSuchPage(page + 1))?;
    let geometry = PageGeometry::of(found);
    let cache = InterpreterCache::new();
    let settings = InterpreterSettings {
        render_content: RenderContent::PAGE,
        ..InterpreterSettings::default()
    };
    let everywhere = KRect::new(0.0, 0.0, geometry.width as f64, geometry.height as f64);
    let mut context = Context::new(
        geometry.to_view(),
        everywhere,
        &cache,
        source.pdf.xref(),
        settings,
    );
    let mut collector = Collector::default();
    interpret_page(found, &mut context, &mut collector);
    Ok(collector.letters)
}

/// Groups letters into lines, adding the spaces that the file only shows as gaps.
pub fn lines(letters: Vec<Letter>) -> Vec<Line> {
    let mut lines: Vec<Line> = Vec::new();
    for letter in letters {
        match lines.last_mut() {
            Some(line) if follows(line, &letter) => {
                if let Some(space) = space_between(line, &letter) {
                    line.letters.push(space);
                }
                line.letters.push(letter);
            }
            _ => lines.push(Line {
                letters: vec![letter],
            }),
        }
    }
    lines
}

fn follows(line: &Line, next: &Letter) -> bool {
    let Some(last) = line.letters.last() else {
        return false;
    };
    let height = last.rect.height().max(1.0);
    (next.rect.y1 - last.rect.y1).abs() < height * 0.5
        && next.rect.x0 > last.rect.x0 - height
        && next.rect.x0 - last.rect.x1 < height * 3.0
}

fn space_between(line: &Line, next: &Letter) -> Option<Letter> {
    let last = line.letters.last()?;
    let gap = next.rect.x0 - last.rect.x1;
    let wide = gap > last.rect.height() * 0.18;
    (wide && last.text != " " && next.text != " ").then(|| Letter {
        text: " ".to_string(),
        glyph: None,
        rect: Rect {
            x0: last.rect.x1,
            x1: next.rect.x0,
            ..last.rect
        },
    })
}

/// The boxes of every place `query` stands on the page, ignoring case.
pub fn search(lines: &[Line], query: &str) -> Vec<Rect> {
    let needle: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for line in lines {
        // Each lowercase character with the letter it came from.
        let hay: Vec<(char, usize)> = line
            .letters
            .iter()
            .enumerate()
            .flat_map(|(i, l)| {
                l.text
                    .chars()
                    .flat_map(char::to_lowercase)
                    .map(move |c| (c, i))
            })
            .collect();
        for window in hay.windows(needle.len()) {
            if window.iter().map(|w| w.0).eq(needle.iter().copied()) {
                found.push(line.rects(window[0].1, window[window.len() - 1].1 + 1));
            }
        }
    }
    found
}

/// One box per line over the letters whose middle lies inside `area`.
pub fn boxes_within(lines: &[Line], area: Rect) -> Vec<Rect> {
    let middle = |r: &Rect| Point::new((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
    lines
        .iter()
        .filter_map(|line| {
            line.letters
                .iter()
                .filter(|l| area.contains(middle(&l.rect)))
                .map(|l| l.rect)
                .reduce(|a, b| a.union(&b))
        })
        .collect()
}
