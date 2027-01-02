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

#[test]
fn measurements_follow_rotation_zoom_two_up_and_document_changes() {
    use super::{Fit, GAP, Layout, PIXELS_PER_POINT};
    let mut tab = linked_text();
    let room = vec2(970., 620.);
    tab.fit = Fit::No;
    let pages = &mut tab.info.pages;
    pages[0].width = 200.;
    pages[0].height = 100.;
    pages[1].width = 150.;
    pages[1].height = 120.;
    pages.push(pages[1]);
    let mut layout = Layout::default();
    layout.update(&mut tab, 1, room);
    assert_eq!(layout.sizes[0], vec2(200., 100.) * PIXELS_PER_POINT);
    let first = layout.sizes.as_ptr();
    layout.update(&mut tab, 1, room);
    assert_eq!(layout.sizes.as_ptr(), first);
    tab.turn = 1;
    tab.zoom = 2.;
    layout.update(&mut tab, 2, room);
    assert_eq!(layout.sizes[0], vec2(100., 200.) * (2. * PIXELS_PER_POINT));
    assert_eq!(layout.widest, layout.sizes[0].x + layout.sizes[1].x + GAP);
    tab.go_to(2);
    tab.fit = Fit::Page;
    layout.update(&mut tab, 2, room);
    assert_eq!(tab.scroll_to, Some(2));
    assert_eq!(layout.sizes.len(), 3);
    assert!((layout.sizes[2].y - (room.y - 32.)).abs() < 0.01);
    let previous = tab.zoom;
    layout.update(&mut tab, 2, room * 0.5);
    assert!(tab.zoom < previous);

    let mut changed = DocInfo::read(tab.history.current()).unwrap();
    changed.pages[0].width = 320.;
    tab.refresh(changed);
    layout.update(&mut tab, 2, room);
    assert_eq!(layout.sizes.len(), 2);
    assert_eq!(layout.sizes[0].y, 320. * (tab.zoom * PIXELS_PER_POINT));

    let mut other = linked_text();
    other.id = tab.id + 1;
    other.version = tab.version;
    other.turn = tab.turn;
    other.fit = Fit::No;
    other.zoom = tab.zoom;
    layout.update(&mut other, 2, room);
    assert_eq!(
        layout.sizes[0].y,
        other.info.pages[0].width * (tab.zoom * PIXELS_PER_POINT)
    );
}

#[test]
fn offscreen_rows_keep_their_space_but_have_no_hover_targets() {
    Context::default()
        .run_ui(Default::default(), |ui| {
            ui.set_clip_rect(Rect::from_min_size(Pos2::ZERO, vec2(240., 80.)));
            let size = vec2(200., 110.);
            let first = ui.next_auto_id();
            let top = super::row_area(ui, size);
            assert!(ui.ctx().read_response(first).is_some());
            let second = ui.next_auto_id();
            let bottom = super::row_area(ui, size);
            assert!(ui.ctx().read_response(second).is_none());
            assert_eq!(top.size(), bottom.size());
            assert_eq!(bottom.top(), top.bottom() + ui.spacing().item_spacing.y);
            assert_eq!(ui.min_rect().bottom(), bottom.bottom());
        })
        .drop_without_applying_deltas();
}

#[test]
fn cached_two_up_view_keeps_the_chosen_right_page() {
    let mut page = Page::new();
    page.app.two_up = true;
    page.app.tabs[0].go_to(1);
    for _ in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(480., 220.))),
            events: vec![Event::PointerMoved(pos2(100., 60.))],
            ..Default::default()
        };
        page.ctx
            .run_ui(input, |ui| super::show(&mut page.app, ui))
            .drop_without_applying_deltas();
        assert_eq!(page.app.tabs[0].page, 1);
        assert_eq!(page.app.tabs[0].scroll_to, None);
    }
}
