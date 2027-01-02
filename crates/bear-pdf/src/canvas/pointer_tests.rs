//! Exercise cursor changes, clicks and text selection over a page link.

use super::{App, Point, Sheet, Tab, page_shown, select};
use crate::doc::DocInfo;
use bear_pdf_core::edit::{self, Edit};
use bear_pdf_core::links::{Link, Target};
use bear_pdf_core::pictures;
use egui::{Context, CursorIcon, Event, FullOutput, Pos2, Rect, Shape};
use egui::{pos2, vec2};
use std::sync::Arc;

struct Page {
    app: App,
    ctx: Context,
    sheet: Sheet,
    word: Rect,
}

fn linked_text() -> Tab {
    let icon = include_bytes!("../../../../packaging/bear-pdf-256.png");
    let pages = pictures::to_pdf(&[icon.to_vec(), icon.to_vec()]).unwrap();
    let add = Edit::AddText {
        page: 0,
        at: Point::new(12., 20.),
        text: "Bear".into(),
        size: 14.,
        color: [0; 3],
    };
    let bytes = Arc::new(edit::apply(&Arc::new(pages), &add).unwrap());
    let mut info = DocInfo::read(&bytes).unwrap();
    let link = Link {
        rect: info.lines(0)[0].rect(),
        target: Target::Page(1),
    };
    info.links.push((0, link));
    Tab::new(1, "link.pdf".into(), bytes, info)
}

impl Page {
    fn new() -> Self {
        let ctx = Context::default();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&creation, vec![]);
        app.dialog = None;
        let tab = linked_text();
        let size = tab.info.pages[0];
        let extent = vec2(size.width, size.height) * 2.;
        let sheet = Sheet {
            page: 0,
            rect: Rect::from_min_size(pos2(8., 8.), extent),
            scale: 2.,
            turn: 0,
        };
        let word = sheet.area(tab.info.links[0].1.rect);
        app.tabs.push(tab);
        let mut page = Self {
            app,
            ctx,
            sheet,
            word,
        };
        page.frame([]);
        page
    }

    fn frame(&mut self, events: impl IntoIterator<Item = Event>) -> FullOutput {
        let input = egui::RawInput {
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            page_shown(&mut self.app, ui, self.sheet);
            select::follow(&mut self.app, ui, &[self.sheet], ui.clip_rect());
        });
        output.textures_delta.clear();
        output
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
fn cursor_follows_links_even_when_the_page_drawing_is_identical() {
    let mut page = Page::new();
    assert!(eframe::App::reuse_pointer_frames(&page.app));
    let link = page.word.center();
    let plain = link + vec2(0., 60.);
    let disabled = page.frame([Event::PointerMoved(link)]);
    assert_eq!(disabled.platform_output.cursor_icon, CursorIcon::Text);
    page.app.follow_links = true;
    let away = page.frame([Event::PointerMoved(plain)]);
    let over = page.frame([Event::PointerMoved(link)]);
    assert_eq!(away.shapes, over.shapes);
    assert_eq!(away.platform_output.cursor_icon, CursorIcon::Text);
    assert_eq!(over.platform_output.cursor_icon, CursorIcon::PointingHand);
    page.frame([button(link, true)]);
    assert_eq!(page.app.tab().unwrap().page, 0);
    page.frame([button(link, false)]);
    assert_eq!(page.app.tab().unwrap().scroll_to, Some(1));
}

#[test]
fn dragging_across_a_link_paints_the_selection_without_following_it() {
    let mut page = Page::new();
    page.app.follow_links = true;
    let from = page.word.left_center() + vec2(0.5, 0.);
    let to = page.word.right_center() + vec2(2., 0.);
    page.frame([Event::PointerMoved(from)]);
    page.frame([button(from, true)]);
    let moved = page.frame([Event::PointerMoved(to)]);
    assert_eq!(page.app.tools.selection.as_ref().unwrap().text, "Bear");
    // The page paints before the drag updates the selected range.
    assert!(
        moved.viewport_output[&egui::ViewportId::ROOT]
            .repaint_delay
            .is_zero()
    );
    let held = page.frame([]);
    assert!(
        held.shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Rect(r) if r.rect == page.word))
    );
    page.frame([button(to, false)]);
    assert!(page.app.tools.anchor.is_none());
    assert_eq!(page.app.tools.selection.as_ref().unwrap().text, "Bear");
    assert_eq!(page.app.tab().unwrap().scroll_to, None);
}
