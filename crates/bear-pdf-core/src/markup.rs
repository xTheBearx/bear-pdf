//! The drawings of the redline marks: strike-outs, comments, clouds, callouts, stamps,
//! revision triangles and measurements.
//!
//! All are drawn as seen (from the top left, downwards), so that a turned page shows them
//! upright.

use lopdf::{Dictionary, Document, Object, dictionary};

use crate::annotate::{Annotation, Parts, Shape};
use crate::appearance::{self, Color, numbers};
use crate::geometry::{PageGeometry, Point, Rect};
use crate::lettering;
use crate::{Error, Result, images};

/// Where a stamp or signature keeps the size of its lettering.
pub(crate) const SIZE_KEY: &str = "BearSize";
/// The side of a revision triangle, in points.
const TRIANGLE: f32 = 24.0;
/// The space between a box's edge and its words.
const PAD: f32 = 4.0;

/// The `cm` command that lets drawing be done as the page is seen.
pub(crate) fn as_seen(g: PageGeometry) -> String {
    let origin = g.to_file(Point::new(0.0, 0.0));
    let right = g.to_file(Point::new(1.0, 0.0));
    let down = g.to_file(Point::new(0.0, 1.0));
    format!(
        "{} {} {} {} {} {} cm\n",
        right.0 - origin.0,
        right.1 - origin.1,
        down.0 - origin.0,
        down.1 - origin.1,
        origin.0,
        origin.1,
    )
}

/// One line of words with its left end and baseline at `x`, `y`.
pub(crate) fn words(text: &str, x: f32, y: f32, size: f32) -> Result<String> {
    let words = lettering::words(text)?;
    Ok(format!(
        "BT /{} {size} Tf 1 0 0 -1 {x} {y} Tm {} Tj ET\n",
        words.font,
        words.hex()
    ))
}

pub(crate) fn width_of(text: &str, size: f32) -> Result<f32> {
    Ok(lettering::words(text)?.width * size)
}

fn frame(r: Rect, paint: &str) -> String {
    format!(
        "{} {} {} {} re {paint}\n",
        r.x0,
        r.y0,
        r.width(),
        r.height()
    )
}

fn segment(a: Point, b: Point) -> String {
    format!("{} {} m {} {} l S\n", a.x, a.y, b.x, b.y)
}

/// Two short lines that make the head of an arrow ending at `tip`.
fn head(from: Point, tip: Point, length: f32) -> String {
    let angle = (tip.y - from.y).atan2(tip.x - from.x);
    let barb = |turn: f32| {
        let a = angle + turn;
        Point::new(tip.x - length * a.cos(), tip.y - length * a.sin())
    };
    segment(barb(0.45), tip) + &segment(barb(-0.45), tip)
}

/// What a mark looks like and says, in view coordinates.
struct Mark {
    subtype: &'static str,
    kind: &'static str,
    area: Rect,
    commands: String,
    contents: String,
    entries: Dictionary,
}

fn strike(rects: &[Rect]) -> Result<Mark> {
    let mut area = *rects
        .first()
        .ok_or(Error::Refused("There are no words to strike out here."))?;
    let mut commands = String::new();
    for r in rects {
        area = area.union(r);
        let y = r.y0 + r.height() * 0.55;
        commands += &segment(Point::new(r.x0, y), Point::new(r.x1, y));
    }
    Ok(Mark {
        subtype: "StrikeOut",
        kind: "Strike-out",
        area,
        commands,
        contents: String::new(),
        entries: Dictionary::new(),
    })
}

/// The box that words take with their top left at `at`, as `block` draws it.
pub(crate) fn text_box(at: Point, text: &str, size: f32) -> Rect {
    let wide = text
        .lines()
        .map(|l| width_of(l, size).unwrap_or(size * 0.5 * l.chars().count() as f32))
        .fold(0.0, f32::max);
    let tall = text.lines().count().max(1) as f32 * size * 1.2;
    Rect {
        x0: at.x,
        y0: at.y,
        x1: at.x + wide + 2.0 * PAD,
        y1: at.y + tall + 2.0 * PAD,
    }
}

/// A picture fitted into `area` without stretching it.
fn picture(
    doc: &mut Document,
    area: Rect,
    data: &[u8],
    resources: &mut Dictionary,
) -> Result<Mark> {
    if area.width() < 4.0 || area.height() < 4.0 {
        return Err(Error::Refused("Drag out a larger area for the picture."));
    }
    let image = image::load_from_memory(data)?.to_rgba8();
    let (w, h) = (image.width() as f32, image.height() as f32);
    let scale = (area.width() / w).min(area.height() / h);
    let (w, h) = (w * scale, h * scale);
    resources.set(
        "XObject",
        dictionary! { "Picture" => images::add(doc, &image)? },
    );
    Ok(Mark {
        subtype: "Stamp",
        kind: "Picture",
        area: Rect {
            x0: area.x0,
            y0: area.y0,
            x1: area.x0 + w,
            y1: area.y0 + h,
        },
        commands: format!(
            "q {w} 0 0 {} {} {} cm /Picture Do Q\n",
            -h,
            area.x0,
            area.y0 + h
        ),
        contents: String::new(),
        entries: Dictionary::new(),
    })
}

/// The lines of a comment and the box they need with its top left at `at`.
fn block(at: Point, text: &str, size: f32) -> Result<(Rect, String)> {
    if text.trim().is_empty() {
        return Err(Error::Refused("Type the comment first."));
    }
    let mut wide: f32 = 0.0;
    let mut commands = String::new();
    for (i, line) in text.lines().enumerate() {
        wide = wide.max(width_of(line, size)?);
        let y = at.y + PAD + size * (0.8 + 1.2 * i as f32);
        commands += &words(line, at.x + PAD, y, size)?;
    }
    let tall = text.lines().count() as f32 * size * 1.2;
    let area = Rect {
        x0: at.x,
        y0: at.y,
        x1: at.x + wide + 2.0 * PAD,
        y1: at.y + tall + 2.0 * PAD,
    };
    Ok((area, commands))
}

fn comment(at: Point, text: &str, size: f32) -> Result<Mark> {
    let (area, commands) = block(at, text, size)?;
    Ok(Mark {
        subtype: "FreeText",
        kind: "Comment",
        area,
        commands,
        contents: text.to_string(),
        entries: dictionary! { "DA" => Object::string_literal(format!("/Helv {size} Tf 0 g")) },
    })
}

fn callout(g: PageGeometry, tip: Point, at: Point, text: &str, size: f32) -> Result<Mark> {
    let (area, lines) = block(at, text, size)?;
    // The leader leaves the side of the box nearer to what it points at.
    let x = if tip.x < (area.x0 + area.x1) / 2.0 {
        area.x0
    } else {
        area.x1
    };
    let from = Point::new(x, (area.y0 + area.y1) / 2.0);
    let commands = format!("1 g {} 0 g\n", frame(area, "f"))
        + &frame(area, "S")
        + &segment(from, tip)
        + &head(from, tip, 8.0)
        + &lines;
    let leader = Rect::from_corners(
        Point::new(tip.x - 8.0, tip.y - 8.0),
        Point::new(tip.x + 8.0, tip.y + 8.0),
    );
    let (a, b) = (g.to_file(tip), g.to_file(from));
    Ok(Mark {
        subtype: "FreeText",
        kind: "Callout",
        area: area.union(&leader),
        commands,
        contents: text.to_string(),
        entries: dictionary! {
            "IT" => "FreeTextCallout",
            "CL" => numbers(&[a.0, a.1, b.0, b.1]),
            "DA" => Object::string_literal(format!("/Helv {size} Tf 0 g")),
        },
    })
}

/// Scallops from `a` to `b`, bulging to the left of the way walked.
fn scallops(a: Point, b: Point) -> String {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx.hypot(dy);
    let count = (length / 14.0).ceil().max(1.0);
    let (sx, sy) = (dx / count, dy / count);
    // Out of the rectangle, which is walked clockwise on screen.
    let (ox, oy) = (sy * 0.6, -sx * 0.6);
    let mut out = String::new();
    for i in 0..count as usize {
        let (x, y) = (a.x + sx * i as f32, a.y + sy * i as f32);
        out += &format!(
            "{} {} {} {} {} {} c\n",
            x + ox,
            y + oy,
            x + sx + ox,
            y + sy + oy,
            x + sx,
            y + sy
        );
    }
    out
}

fn cloud(g: PageGeometry, r: Rect) -> Result<Mark> {
    if r.width() < 8.0 || r.height() < 8.0 {
        return Err(Error::Refused("Drag out a larger area for the cloud."));
    }
    let corners = [
        Point::new(r.x0, r.y0),
        Point::new(r.x1, r.y0),
        Point::new(r.x1, r.y1),
        Point::new(r.x0, r.y1),
    ];
    let mut commands = format!("{} {} m\n", r.x0, r.y0);
    for i in 0..4 {
        commands += &scallops(corners[i], corners[(i + 1) % 4]);
    }
    commands += "h S\n";
    let flat: Vec<f32> = corners
        .iter()
        .flat_map(|&p| {
            let q = g.to_file(p);
            [q.0, q.1]
        })
        .collect();
    Ok(Mark {
        subtype: "Polygon",
        kind: "Revision cloud",
        area: Rect {
            x0: r.x0 - 9.0,
            y0: r.y0 - 9.0,
            x1: r.x1 + 9.0,
            y1: r.y1 + 9.0,
        },
        commands,
        contents: String::new(),
        entries: dictionary! {
            "IT" => "PolygonCloud",
            "Vertices" => numbers(&flat),
            "BE" => dictionary! { "S" => "C", "I" => 1 },
        },
    })
}

fn triangle(g: PageGeometry, at: Point, label: &str) -> Result<Mark> {
    if label.trim().is_empty() {
        return Err(Error::Refused(
            "Type the revision's number or letter first.",
        ));
    }
    let h = TRIANGLE * 0.866;
    let corners = [
        Point::new(at.x, at.y - h * 0.6),
        Point::new(at.x + TRIANGLE / 2.0, at.y + h * 0.4),
        Point::new(at.x - TRIANGLE / 2.0, at.y + h * 0.4),
    ];
    let size = 9.0;
    let commands = format!(
        "1 g {} {} m {} {} l {} {} l h B 0 g\n",
        corners[0].x, corners[0].y, corners[1].x, corners[1].y, corners[2].x, corners[2].y
    ) + &words(
        label,
        at.x - width_of(label, size)? / 2.0,
        at.y + h * 0.28,
        size,
    )?;
    let flat: Vec<f32> = corners
        .iter()
        .flat_map(|&p| {
            let q = g.to_file(p);
            [q.0, q.1]
        })
        .collect();
    Ok(Mark {
        subtype: "Polygon",
        kind: "Revision mark",
        area: Rect {
            x0: corners[2].x - 2.0,
            y0: corners[0].y - 2.0,
            x1: corners[1].x + 2.0,
            y1: corners[1].y + 2.0,
        },
        commands,
        contents: format!("Revision {label}"),
        entries: dictionary! { "Vertices" => numbers(&flat) },
    })
}

fn measure(g: PageGeometry, from: Point, to: Point, label: &str) -> Result<Mark> {
    let size = 10.0;
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = dx.hypot(dy).max(1.0);
    // Short strokes across each end.
    let across = Point::new(-dy / length * 6.0, dx / length * 6.0);
    let tick = |p: Point| {
        segment(
            Point::new(p.x - across.x, p.y - across.y),
            Point::new(p.x + across.x, p.y + across.y),
        )
    };
    let wide = width_of(label, size)?;
    let middle = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
    let plate = Rect {
        x0: middle.x - wide / 2.0 - 2.0,
        y0: middle.y - size * 0.7,
        x1: middle.x + wide / 2.0 + 2.0,
        y1: middle.y + size * 0.6,
    };
    let commands = segment(from, to)
        + &tick(from)
        + &tick(to)
        + &head(from, to, 7.0)
        + &head(to, from, 7.0)
        + &format!("q 1 g {}Q\n", frame(plate, "f"))
        + &words(label, plate.x0 + 2.0, middle.y + size * 0.3, size)?;
    let ends = Rect::from_corners(from, to).union(&plate);
    let (a, b) = (g.to_file(from), g.to_file(to));
    Ok(Mark {
        subtype: "Line",
        kind: "Measurement",
        area: Rect {
            x0: ends.x0 - 8.0,
            y0: ends.y0 - 8.0,
            x1: ends.x1 + 8.0,
            y1: ends.y1 + 8.0,
        },
        commands,
        contents: label.to_string(),
        entries: dictionary! { "IT" => "LineDimension", "L" => numbers(&[a.0, a.1, b.0, b.1]) },
    })
}

struct Stamp<'a> {
    area: Rect,
    title: &'a str,
    lines: &'a [String],
    picture: Option<&'a [u8]>,
    size: Option<f32>,
}

/// A stamp's drawing. With a lettering size the box starts at the top left of `stamp.area`
/// and is as large as that size needs. Without one, `stamp.area` is the most room it may
/// take: the words are as large as fits in it. Either way the box closes round them.
fn stamp(doc: &mut Document, stamp: Stamp, resources: &mut Dictionary) -> Result<Mark> {
    let room = stamp.area;
    if stamp.size.is_none() && (room.width() < 40.0 || room.height() < 20.0) {
        return Err(Error::Refused("Drag out a larger area for the stamp."));
    }
    let inside = room.width() - 2.0 * PAD;
    let image = match stamp.picture {
        Some(data) => Some(image::load_from_memory(data)?.to_rgba8()),
        None => None,
    };
    // A picture takes the upper part.
    let (pw, ph) = image.as_ref().map_or((0.0, 0.0), |i| {
        let (iw, ih) = (i.width() as f32, i.height() as f32);
        // At a set size the picture is in step with the lettering.
        let scale = match stamp.size {
            Some(size) => size * 4.0 / ih,
            None => (inside / iw).min((room.height() * 0.45 - PAD) / ih),
        };
        (iw * scale, ih * scale)
    });
    let top = if ph > 0.0 {
        room.y0 + ph + PAD / 2.0
    } else {
        room.y0
    };
    let mut widest = width_of(stamp.title, 1.4)?;
    for line in stamp.lines {
        widest = widest.max(width_of(line, 1.0)?);
    }
    // The heading, each line and the letters' tails below the last one.
    let rows = 1.8 + 1.2 * stamp.lines.len() as f32;
    let fitting = ((room.y1 - top - PAD / 2.0) / rows).min(inside / widest.max(0.1));
    let size = stamp.size.unwrap_or(fitting);
    let r = Rect {
        x0: room.x0,
        y0: room.y0,
        x1: room.x0 + (widest * size).max(pw) + 2.0 * PAD,
        y1: top + size * rows + PAD / 2.0,
    };
    let mut commands = format!("1.5 w\n{}", frame(r, "S"));
    let mut y = top + size * 1.4;
    commands += &words(stamp.title, r.x0 + PAD, y, size * 1.4)?;
    for line in stamp.lines {
        y += size * 1.2;
        commands += &words(line, r.x0 + PAD, y, size)?;
    }
    if let Some(image) = image {
        commands += &format!(
            "q {pw} 0 0 {} {} {} cm /Picture Do Q\n",
            -ph,
            r.x0 + PAD,
            r.y0 + PAD / 2.0 + ph
        );
        resources.set(
            "XObject",
            dictionary! { "Picture" => images::add(doc, &image)? },
        );
    }
    let mut contents = vec![stamp.title.to_string()];
    contents.extend_from_slice(stamp.lines);
    Ok(Mark {
        subtype: "Stamp",
        kind: "Stamp",
        area: Rect {
            x0: r.x0 - 1.0,
            y0: r.y0 - 1.0,
            x1: r.x1 + 1.0,
            y1: r.y1 + 1.0,
        },
        commands,
        contents: contents.join("\n"),
        // Kept so that the next signer can match it.
        entries: dictionary! { SIZE_KEY => Object::Real(size.into()) },
    })
}

fn mark(
    doc: &mut Document,
    g: PageGeometry,
    shape: &Shape,
    resources: &mut Dictionary,
) -> Result<Mark> {
    match shape {
        Shape::StrikeOut(rects) => strike(rects),
        Shape::Text { at, text, size } => comment(*at, text, *size),
        Shape::Cloud(r) => cloud(g, *r),
        Shape::Callout {
            tip,
            at,
            text,
            size,
        } => callout(g, *tip, *at, text, *size),
        Shape::Stamp {
            area,
            title,
            lines,
            picture,
            size,
        } => {
            let new = Stamp {
                area: *area,
                title,
                lines,
                picture: picture.as_ref().map(|p| p.as_slice()),
                size: *size,
            };
            stamp(doc, new, resources)
        }
        Shape::Revision { at, label } => triangle(g, *at, label),
        Shape::Picture { area, data } => picture(doc, *area, data, resources),
        Shape::Measure { from, to, label } => measure(g, *from, *to, label),
        _ => Err(Error::Refused("This mark cannot be drawn.")),
    }
}

fn colored(color: Color, width: f32, commands: &str) -> String {
    // Lines and words take the mark's colour; white grounds set their own.
    let [r, g, b] = color.map(|v| f32::from(v) / 255.0);
    let ink = format!("{r:.3} {g:.3} {b:.3} rg\n");
    let body = commands.replace("0 g\n", &ink);
    format!(
        "{}{ink}{width} w 1 J 1 j\n{body}",
        appearance::stroke(color)
    )
}

pub(crate) fn parts(
    doc: &mut Document,
    g: PageGeometry,
    a: &Annotation,
) -> Result<(Parts, Dictionary)> {
    let mut resources = Dictionary::new();
    let mark = mark(doc, g, &a.shape, &mut resources)?;
    resources.set("Font", lettering::fonts(doc, &mark.commands)?);
    let mut entries = mark.entries;
    entries.set("Subj", lopdf::text_string(mark.kind));
    entries.set("Contents", lopdf::text_string(&mark.contents));
    if mark.subtype == "StrikeOut"
        && let Shape::StrikeOut(rects) = &a.shape
    {
        let quads: Vec<f32> = rects
            .iter()
            .flat_map(|r| {
                [(r.x0, r.y0), (r.x1, r.y0), (r.x0, r.y1), (r.x1, r.y1)]
                    .map(|(x, y)| g.to_file(Point::new(x, y)))
                    .into_iter()
                    .flat_map(|p| [p.0, p.1])
            })
            .collect();
        entries.set("QuadPoints", numbers(&quads));
    }
    let parts = Parts {
        subtype: mark.subtype,
        bounds: g.rect_to_file(mark.area),
        commands: as_seen(g) + &colored(a.color, a.width, &mark.commands),
        entries,
    };
    Ok((parts, resources))
}
