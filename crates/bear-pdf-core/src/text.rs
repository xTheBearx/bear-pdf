//! Finds the words on a page and where they are, for search, highlighting and text editing.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, RenderContent, SoftMask, interpret_page,
};
use hayro::kurbo::{Affine, BezPath, Point as KPoint, Rect as KRect};

use crate::geometry::{PageGeometry, Point, Rect};
use crate::render::Source;
use crate::{Error, Result};

/// The direction letters advance on the displayed page, to the nearest quarter turn.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Right,
    Down,
    Left,
    Up,
}

impl Direction {
    fn of(place: Affine, mode: WritingMode) -> Self {
        let [a, b, c, d, _, _] = place.as_coeffs();
        let (x, y) = match mode {
            WritingMode::Horizontal => (a, b),
            WritingMode::Vertical => (-c, -d),
        };
        match (x.abs() >= y.abs(), x < 0.0, y < 0.0) {
            (true, false, _) => Self::Right,
            (true, true, _) => Self::Left,
            (false, _, false) => Self::Down,
            (false, _, true) => Self::Up,
        }
    }

    /// Use local coordinates where reading always advances to the right.
    fn local(self, p: Point) -> Point {
        match self {
            Self::Right => p,
            Self::Down => Point::new(p.y, -p.x),
            Self::Left => Point::new(-p.x, -p.y),
            Self::Up => Point::new(-p.y, p.x),
        }
    }

    fn rect(self, r: Rect) -> Rect {
        Rect::from_corners(
            self.local(Point::new(r.x0, r.y0)),
            self.local(Point::new(r.x1, r.y1)),
        )
    }

    fn inverse(self) -> Self {
        match self {
            Self::Down => Self::Up,
            Self::Up => Self::Down,
            other => other,
        }
    }
}

/// One drawn letter.
#[derive(Debug, Clone)]
pub struct Letter {
    pub text: String,
    pub rect: Rect,
    pub direction: Direction,
    /// Its place in drawing order; `None` for a space that is only a gap in the file.
    pub glyph: Option<usize>,
}

/// Letters that stand together on one line.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub letters: Vec<Letter>,
}

impl Line {
    fn direction(&self) -> Direction {
        self.letters
            .first()
            .map(|l| l.direction)
            .unwrap_or_default()
    }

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
    remaining: Option<usize>,
    exceeded: bool,
}

impl Collector {
    fn accept(&mut self, bytes: usize) -> bool {
        if let Some(left) = &mut self.remaining {
            let cost = size_of::<Letter>().saturating_add(bytes);
            if cost > *left {
                self.exceeded = true;
                return false;
            }
            *left -= cost;
        }
        true
    }
}

impl<'a> Device<'a> for Collector {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        if self.exceeded {
            return;
        }
        for glyph in run.glyphs() {
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => "\u{fffd}".to_string(),
            };
            if !self.accept(text.len()) {
                return;
            }
            let advance = match &**glyph {
                Glyph::Outline(g) => g.advance_width(),
                Glyph::Type3(g) => g.advance_width(),
            };
            let place = props.transform * glyph.transform();
            let rect = glyph_box(place, advance.unwrap_or(500.0) as f64);
            let glyph = Some(self.letters.len());
            let direction = Direction::of(place, run.writing_mode());
            self.letters.push(Letter {
                text,
                rect,
                direction,
                glyph,
            });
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
    collect(source, page, None)
}

type Letters = Result<Vec<Letter>>;

/// Limit glyph storage during collection, before grouping and searching.
pub fn bounded_letters(src: &Source, page: usize, limit: usize) -> Letters {
    collect(src, page, Some(limit))
}

fn collect(source: &Source, page: usize, remaining: Option<usize>) -> Letters {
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
    let mut collector = Collector {
        remaining,
        ..Default::default()
    };
    interpret_page(found, &mut context, &mut collector);
    if collector.exceeded {
        return Err(Error::Refused("Too much text on this page for mobile."));
    }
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
    if next.direction != last.direction {
        return false;
    }
    let a = last.direction.rect(last.rect);
    let b = next.direction.rect(next.rect);
    let height = a.height().max(1.0);
    (b.y1 - a.y1).abs() < height * 0.5 && b.x0 > a.x0 - height && b.x0 - a.x1 < height * 3.0
}

fn space_between(line: &Line, next: &Letter) -> Option<Letter> {
    let last = line.letters.last()?;
    let direction = last.direction;
    let a = direction.rect(last.rect);
    let b = direction.rect(next.rect);
    let wide = b.x0 - a.x1 > a.height() * 0.18;
    (wide && last.text != " " && next.text != " ").then(|| Letter {
        text: " ".to_string(),
        glyph: None,
        direction,
        rect: direction.inverse().rect(Rect {
            x0: a.x1,
            x1: b.x0,
            ..a
        }),
    })
}

/// The boxes of every place `query` stands on the page; `match_case` tells capitals apart.
pub fn search(lines: &[Line], query: &str, match_case: bool) -> Vec<Rect> {
    let fold = |c: char| -> Vec<char> {
        if match_case {
            vec![c]
        } else {
            c.to_lowercase().collect()
        }
    };
    let needle: Vec<char> = query.chars().flat_map(fold).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for line in lines {
        // Each character, folded as the words are, with the letter it came from.
        let hay: Vec<(char, usize)> = line
            .letters
            .iter()
            .enumerate()
            .flat_map(|(i, l)| l.text.chars().flat_map(fold).map(move |c| (c, i)))
            .collect();
        for window in hay.windows(needle.len()) {
            if window.iter().map(|w| w.0).eq(needle.iter().copied()) {
                found.push(line.rects(window[0].1, window[window.len() - 1].1 + 1));
            }
        }
    }
    found
}

/// A place in the text: a line, and how many of its letters come before.
type Caret = (usize, usize);

/// How far `p` lies across a line and then beyond its ends, in reading order.
fn distance(line: &Line, p: Point) -> (f32, f32) {
    let direction = line.direction();
    let r = direction.rect(line.rect());
    let p = direction.local(p);
    let beyond = |at: f32, low: f32, high: f32| (low - at).max(at - high).max(0.0);
    (beyond(p.y, r.y0, r.y1), beyond(p.x, r.x0, r.x1))
}

fn nearest(lines: &[Line], p: Point) -> Option<usize> {
    (0..lines.len()).min_by(|&a, &b| {
        let (a, b) = (distance(&lines[a], p), distance(&lines[b], p));
        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    })
}

fn caret(lines: &[Line], p: Point) -> Option<Caret> {
    let at = nearest(lines, p)?;
    let direction = lines[at].direction();
    let x = direction.local(p).x;
    let before = |l: &&Letter| {
        let rect = direction.rect(l.rect);
        (rect.x0 + rect.x1) / 2.0 < x
    };
    Some((at, lines[at].letters.iter().filter(before).count()))
}

/// Whether `p` is on a line of text, not merely somewhere near one.
pub fn on_text(lines: &[Line], p: Point) -> bool {
    nearest(lines, p).is_some_and(|at| {
        let (above, beside) = distance(&lines[at], p);
        let reach = lines[at].direction().rect(lines[at].rect()).height() / 2.0;
        above <= reach && beside <= reach
    })
}

/// Selected words: one box per line, and the words with the lines apart.
#[derive(Debug, Default, PartialEq)]
pub struct Selected {
    pub boxes: Vec<Rect>,
    pub text: String,
}

fn between(lines: &[Line], a: Caret, b: Caret) -> Selected {
    let (start, end) = if a <= b { (a, b) } else { (b, a) };
    let mut selected = Selected::default();
    let mut words = Vec::new();
    for (i, line) in lines.iter().enumerate().take(end.0 + 1).skip(start.0) {
        let from = if i == start.0 { start.1 } else { 0 };
        let to = if i == end.0 {
            end.1
        } else {
            line.letters.len()
        };
        if from < to {
            selected.boxes.push(line.rects(from, to));
            let letters = line.letters[from..to].iter();
            words.push(letters.map(|l| l.text.as_str()).collect::<String>());
        }
    }
    selected.text = words.join("\n");
    selected
}

/// The text from one point to another, as dragging selects it in a word processor: whole
/// lines in between, and the first and last line from and to the pointer.
pub fn span(lines: &[Line], from: Point, to: Point) -> Selected {
    match (caret(lines, from), caret(lines, to)) {
        (Some(a), Some(b)) => between(lines, a, b),
        _ => Selected::default(),
    }
}

/// The word under `p`, as a double click selects it.
pub fn word_at(lines: &[Line], p: Point) -> Selected {
    let Some((line, at)) = caret(lines, p) else {
        return Selected::default();
    };
    let letters = &lines[line].letters;
    let gap = |l: &Letter| l.text.trim().is_empty();
    // The letter under the pointer, which may lie just before the nearest caret.
    let direction = lines[line].direction();
    let x = direction.local(p).x;
    let under = letters.iter().position(|l| {
        let rect = direction.rect(l.rect);
        x >= rect.x0 && x < rect.x1
    });
    let at = under.unwrap_or(at.min(letters.len().saturating_sub(1)));
    let start = letters[..at].iter().rposition(gap).map_or(0, |i| i + 1);
    let end = letters[at..]
        .iter()
        .position(gap)
        .map_or(letters.len(), |i| at + i);
    between(lines, (line, start), (line, end))
}

/// The whole line under `p`, as a triple click selects it.
pub fn line_at(lines: &[Line], p: Point) -> Selected {
    match nearest(lines, p) {
        Some(line) => between(lines, (line, 0), (line, lines[line].letters.len())),
        None => Selected::default(),
    }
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
