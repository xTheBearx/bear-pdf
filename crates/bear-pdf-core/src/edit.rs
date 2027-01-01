//! The one entry point for changing a file: an [`Edit`] applied to its bytes.

use std::sync::Arc;

use lopdf::{Document, ObjectId};

use crate::annotate::{self, Annotation};
use crate::appearance::{Color, fill};
use crate::certificate::Identity;
use crate::compress::{self, Level};
use crate::editable;
use crate::fields::{self, NewField};
use crate::geometry::{Point, Rect};
use crate::pdf::{add_resource, draw_on_page, load, page_id, save};
use crate::render::Source;
use crate::revisions::{self, Row};
use crate::stamping::{Numbering, Watermark};
use crate::timestamp::Stamper;
use crate::{
    Error, Result, Step, details, forms, images, lettering, markup, merge, outline, pages, paging,
    redact, scale, sign, stamping, textedit,
};

/// What a certificate signature is made with.
#[derive(Debug, Clone)]
pub enum Signing {
    /// A `.p12` or `.pfx` file's bytes and its password.
    File {
        certificate: Arc<Vec<u8>>,
        password: String,
    },
    /// A key that stays where it is kept, opened when the signing is done: opening one can
    /// wait on a card, an agent or a question from the system.
    Held(Opener),
}

/// Opens an identity.
pub type Open = dyn Fn() -> std::result::Result<Identity, String> + Send + Sync;

#[derive(Clone)]
pub struct Opener(pub Arc<Open>);

impl std::fmt::Debug for Opener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Opener")
    }
}

impl Signing {
    /// Signs with an identity that is open already.
    pub fn with(identity: Identity) -> Self {
        Signing::Held(Opener(Arc::new(move || Ok(identity.clone()))))
    }
}

#[derive(Debug, Clone)]
pub enum Edit {
    Annotate {
        page: usize,
        annotation: Annotation,
    },
    RemoveAnnotation {
        page: usize,
        index: usize,
    },
    /// Draws a mark already there again.
    ChangeAnnotation {
        page: usize,
        index: usize,
        annotation: Annotation,
    },
    MoveAnnotation {
        page: usize,
        index: usize,
        by: Point,
    },
    /// Stretches a mark whose drawing cannot be made again.
    ResizeAnnotation {
        page: usize,
        index: usize,
        area: Rect,
    },
    /// The comment a mark carries without showing it.
    CommentAnnotation {
        page: usize,
        index: usize,
        text: String,
    },
    AddText {
        page: usize,
        at: Point,
        text: String,
        size: f32,
        color: Color,
    },
    /// A picture file's bytes, drawn into `area`.
    AddImage {
        page: usize,
        area: Rect,
        data: Arc<Vec<u8>>,
    },
    ReplaceText {
        page: usize,
        glyph: usize,
        text: String,
        standard_font: bool,
    },
    Redact {
        areas: Vec<(usize, Rect)>,
    },
    FillField {
        id: ObjectId,
        value: String,
    },
    /// The zero-based PDF option index distinguishes identical labels.
    SelectChoice {
        id: ObjectId,
        index: i64,
    },
    AddField {
        page: usize,
        area: Rect,
        field: NewField,
    },
    RemoveField {
        id: ObjectId,
    },
    /// Adds a row to the file's revision table, making the table at `at` if it has none.
    /// The revision table's rows, in place of those it has. None takes the table away.
    SetRevisions {
        rows: Vec<Row>,
    },
    /// The measuring scale the file keeps.
    SetScale {
        per_unit: f32,
        unit: String,
    },
    AddRevision {
        page: usize,
        at: Point,
        row: Row,
    },
    /// Lays the words of pictured pages under them.
    Recognise,
    Compress(Level),
    /// Signs, with a certificate file or a key held elsewhere.
    Sign {
        page: usize,
        area: Rect,
        signer: Signing,
        reason: String,
        role: String,
        time: String,
        picture: Option<Arc<Vec<u8>>>,
        size: Option<f32>,
        stamper: Option<Stamper>,
    },
    Rotate {
        pages: Vec<usize>,
        degrees: i64,
    },
    DeletePages {
        pages: Vec<usize>,
    },
    MovePage {
        from: usize,
        to: usize,
    },
    /// The bytes of another file, whose pages go before page `at`.
    /// Moves `pages` together to where page `to` is, as they were dragged from page `from`.
    MovePages {
        pages: Vec<usize>,
        from: usize,
        to: usize,
    },
    /// Takes out the title, author, dates and other details.
    RemoveDetails,
    /// Adds a bookmark to a page at the end of the table of contents.
    AddBookmark {
        page: usize,
        title: String,
    },
    RenameBookmark {
        id: ObjectId,
        title: String,
    },
    /// Removes a bookmark and those under it.
    RemoveBookmark {
        id: ObjectId,
    },
    PageNumbers(Numbering),
    Watermark(Watermark),
    /// Hides margins of pages: left, top, right and bottom as seen, in points.
    Crop {
        pages: Vec<usize>,
        margins: [f32; 4],
    },
    /// Puts pages on paper of another size, in points.
    PageSize {
        pages: Vec<usize>,
        width: f32,
        height: f32,
    },
    Insert {
        data: Arc<Vec<u8>>,
        at: usize,
    },
}

/// The view-to-file mapping as a `cm` command, so that drawing can be done as seen.
pub(crate) fn as_seen(source: &Source, page: usize) -> Result<String> {
    Ok(markup::as_seen(source.geometry(page)?))
}

struct NewText<'a> {
    page: usize,
    at: Point,
    text: &'a str,
    size: f32,
    color: Color,
}

fn add_text(doc: &mut Document, source: &Source, new: NewText) -> Result<()> {
    if new.text.trim().is_empty() {
        return Err(Error::Refused("Type the text to add first."));
    }
    let id = page_id(doc, new.page)?;
    let lines = new.text.lines().map(lettering::words);
    let lines = lines.collect::<Result<Vec<_>>>()?;
    let mut commands = as_seen(source, new.page)? + &fill(new.color);
    for (i, line) in lines.iter().enumerate() {
        let baseline = new.at.y + new.size * (0.8 + 1.2 * i as f32);
        let font = lettering::font(doc, line)?;
        let name = add_resource(doc, id, "Font", font.into())?;
        commands += &format!(
            "BT /{name} {} Tf 1 0 0 -1 {} {baseline} Tm {} Tj ET\n",
            new.size,
            new.at.x,
            line.hex()
        );
    }
    draw_on_page(doc, id, commands.into_bytes())
}

fn add_image(
    doc: &mut Document,
    source: &Source,
    page: usize,
    area: Rect,
    data: &[u8],
) -> Result<()> {
    let id = page_id(doc, page)?;
    let picture = image::load_from_memory(data)?.to_rgba8();
    // Fit the picture into the area without stretching it.
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    let scale = (area.width() / w).min(area.height() / h);
    let (w, h) = (w * scale, h * scale);
    let object = images::add(doc, &picture)?;
    let name = add_resource(doc, id, "XObject", object.into())?;
    let commands = as_seen(source, page)?
        + &format!("{w} 0 0 {} {} {} cm /{name} Do\n", -h, area.x0, area.y0 + h);
    draw_on_page(doc, id, commands.into_bytes())
}

/// The edits of marks already in the file.
fn change_mark(doc: &mut Document, source: &Source, edit: &Edit) -> Result<()> {
    match edit {
        Edit::ChangeAnnotation {
            page,
            index,
            annotation,
        } => editable::change(doc, source.geometry(*page)?, *page, *index, annotation),
        Edit::MoveAnnotation { page, index, by } => {
            editable::shift(doc, source.geometry(*page)?, *page, *index, *by)
        }
        Edit::ResizeAnnotation { page, index, area } => {
            editable::resize(doc, source.geometry(*page)?, *page, *index, *area)
        }
        Edit::CommentAnnotation { page, index, text } => {
            editable::comment(doc, *page, *index, text)
        }
        _ => Ok(()),
    }
}

fn change_form(doc: &mut Document, source: &Source, edit: &Edit) -> Result<()> {
    match edit {
        Edit::FillField { id, value } => forms::set(doc, *id, value),
        Edit::SelectChoice { id, index } => forms::select(doc, *id, *index),
        Edit::AddField { page, area, field } => {
            fields::add(doc, source.geometry(*page)?, *page, *area, field)
        }
        Edit::RemoveField { id } => fields::remove(doc, *id),
        _ => Err(Error::Refused("This is not a form edit.")),
    }
}

fn change(doc: &mut Document, source: &Source, edit: &Edit, step: Step) -> Result<()> {
    match edit {
        Edit::Annotate { page, annotation } => {
            annotate::add(doc, source.geometry(*page)?, *page, annotation)
        }
        Edit::RemoveAnnotation { page, index } => annotate::remove(doc, *page, *index),
        Edit::ChangeAnnotation { .. }
        | Edit::MoveAnnotation { .. }
        | Edit::ResizeAnnotation { .. }
        | Edit::CommentAnnotation { .. } => change_mark(doc, source, edit),
        Edit::AddText {
            page,
            at,
            text,
            size,
            color,
        } => {
            let new = NewText {
                page: *page,
                at: *at,
                text,
                size: *size,
                color: *color,
            };
            add_text(doc, source, new)
        }
        Edit::AddImage { page, area, data } => add_image(doc, source, *page, *area, data),
        Edit::ReplaceText {
            page,
            glyph,
            text,
            standard_font,
        } => textedit::replace(doc, source, *page, *glyph, text, *standard_font),
        Edit::Redact { areas } => redact::redact(doc, source, areas),
        Edit::FillField { .. }
        | Edit::SelectChoice { .. }
        | Edit::AddField { .. }
        | Edit::RemoveField { .. } => change_form(doc, source, edit),
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        Edit::Recognise => crate::ocr::recognise(doc, source, step),
        #[cfg(any(target_os = "android", target_os = "ios"))]
        Edit::Recognise => {
            let _ = step;
            Err(Error::Refused("Use Bear PDF on desktop for text recognition."))
        }
        Edit::RemoveDetails => details::remove(doc),
        Edit::AddBookmark { .. }
        | Edit::RenameBookmark { .. }
        | Edit::RemoveBookmark { .. }
        | Edit::SetRevisions { .. }
        | Edit::SetScale { .. }
        | Edit::PageNumbers(_)
        | Edit::Watermark(_)
        | Edit::Crop { .. }
        | Edit::PageSize { .. }
        // These two write the file their own way, in `apply`.
        | Edit::Compress(_)
        | Edit::Sign { .. } => lay_out(doc, source, edit),
        Edit::AddRevision { page, at, row } => revisions::add(doc, source, *page, *at, row),
        Edit::Rotate { pages, degrees } => pages
            .iter()
            .try_for_each(|&p| pages::rotate(doc, p, *degrees)),
        Edit::DeletePages { pages } => pages::delete(doc, pages),
        Edit::MovePage { from, to } => pages::move_page(doc, *from, *to),
        Edit::MovePages { pages, from, to } => pages::move_pages(doc, pages, *from, *to),
        Edit::Insert { data, at } => merge::insert(doc, load(data)?, *at),
    }
}

/// Bookmarks, numbers, watermarks, cropping and paper size.
fn lay_out(doc: &mut Document, source: &Source, edit: &Edit) -> Result<()> {
    match edit {
        Edit::AddBookmark { page, title } => outline::add(doc, *page, title),
        Edit::RenameBookmark { id, title } => outline::rename(doc, *id, title),
        Edit::RemoveBookmark { id } => outline::remove(doc, *id),
        Edit::PageNumbers(what) => stamping::number(doc, source, what),
        Edit::Watermark(what) => stamping::watermark(doc, source, what),
        Edit::Crop { pages, margins } => paging::crop(doc, source, pages, *margins),
        Edit::PageSize {
            pages,
            width,
            height,
        } => paging::resize(doc, source, pages, *width, *height),
        Edit::SetRevisions { rows } => revisions::set(doc, source, rows),
        Edit::SetScale { per_unit, unit } => scale::set(doc, *per_unit, unit),
        _ => Ok(()),
    }
}

/// The file's bytes after `edit`. The input is left as it was.
pub fn apply(bytes: &Arc<Vec<u8>>, edit: &Edit) -> Result<Vec<u8>> {
    apply_watched(bytes, edit, &|_, _| true)
}

/// As [`apply`], telling `step` how far a long change has got and stopping when it says so.
pub fn apply_watched(bytes: &Arc<Vec<u8>>, edit: &Edit, step: Step) -> Result<Vec<u8>> {
    match edit {
        Edit::Compress(level) => compress::compress(bytes, *level),
        Edit::Sign {
            page,
            area,
            signer,
            reason,
            role,
            time,
            picture,
            size,
            stamper,
        } => {
            let identity = match signer {
                Signing::File {
                    certificate,
                    password,
                } => Identity::open(certificate, password)?,
                Signing::Held(opener) => (opener.0)().map_err(Error::Key)?,
            };
            let place = sign::Place {
                page: *page,
                area: *area,
                reason: reason.clone(),
                role: role.clone(),
                time: time.clone(),
                picture: picture.clone(),
                size: *size,
                stamper: stamper.clone(),
            };
            sign::sign(bytes, &identity, &place)
        }
        _ => {
            let mut doc = load(bytes)?;
            let source = Source::new(bytes.clone())?;
            change(&mut doc, &source, edit, step)?;
            save(doc)
        }
    }
}

/// Reuse the checked display source for mobile edits. Write changes to
/// the original object tree so display-only image conversions stay private.
pub fn apply_mobile(bytes: &[u8], source: &Source, edit: &Edit, step: Step) -> Result<Vec<u8>> {
    let mut doc = crate::load_mobile(bytes)?;
    change(&mut doc, source, edit, step)?;
    save(doc)
}

/// A new file holding only the pages `keep`, in that order.
pub fn extract(bytes: &[u8], keep: &[usize]) -> Result<Vec<u8>> {
    let mut doc = load(bytes)?;
    pages::keep(&mut doc, keep)?;
    save(doc)
}
