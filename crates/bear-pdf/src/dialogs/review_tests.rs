//! Exercises tab lifetimes, pending work and forms with headless egui frames.

use super::*;
use crate::{bars, command::Command, doc::DocInfo, jobs::Done};
use bear_pdf_core::{edit, pictures};
use egui::{Event, PointerButton, Pos2};
use std::sync::Arc;

fn new_app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
    app.dialog = None;
    (app, ctx)
}

fn open(app: &mut App, name: &str) {
    let png = include_bytes!("../../../../packaging/bear-pdf-64.png").to_vec();
    let bytes = Arc::new(pictures::to_pdf(&[png.clone(), png]).unwrap());
    let info = DocInfo::read(&bytes).unwrap();
    let path = std::env::temp_dir()
        .join(format!("bear-review-{}", std::process::id()))
        .join(name);
    app.take_done(Done::Read {
        path,
        result: Ok((bytes, info)),
        recovered: false,
        password: None,
    });
}

fn frame(app: &mut App, ctx: &egui::Context, events: Vec<Event>) -> egui::FullOutput {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(1000., 600.),
        )),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        bars::tabs(app, ui);
        crate::props::show(app, ui);
    });
    output.textures_delta.clear();
    output
}

fn locate(output: &egui::FullOutput, name: &str) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(text) if text.galley.text().trim() == name => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("no label for {name}"))
}

fn click(app: &mut App, ctx: &egui::Context, pos: Pos2, button: PointerButton) {
    frame(app, ctx, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            }],
        );
    }
}

#[test]
fn review_context_menu_closes_first_tab() {
    close_from_menu("Close tab", "second.pdf");
}

#[test]
fn review_context_menu_closes_other_tabs() {
    close_from_menu("Close other tabs", "first.pdf");
}

fn close_from_menu(command: &str, remaining: &str) {
    let (mut app, ctx) = new_app();
    open(&mut app, "first.pdf");
    open(&mut app, "second.pdf");
    frame(&mut app, &ctx, vec![]);
    let label = locate(&frame(&mut app, &ctx, vec![]), "first.pdf");
    click(&mut app, &ctx, label, PointerButton::Secondary);
    frame(&mut app, &ctx, vec![]);
    let item = locate(&frame(&mut app, &ctx, vec![]), command);
    click(&mut app, &ctx, item, PointerButton::Primary);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tab().unwrap().name(), remaining);
}

#[test]
fn review_confirm_delete_never_targets_another_document() {
    let (mut app, ctx) = new_app();
    open(&mut app, "pending.pdf");
    app.run(&ctx, Command::DeletePages);
    assert!(matches!(app.dialog, Some(Dialog::ConfirmDelete(_))));
    open(&mut app, "later.pdf");
    assert_eq!(app.tab().unwrap().name(), "pending.pdf");
    if let Some(question) = app.dialog.take() {
        answer(&mut app, &ctx, question, Answer::Yes);
    }
    let later = app.tabs.iter().find(|t| t.name() == "later.pdf");
    let wrong = later.is_some_and(|t| t.busy);
    wait_for_edits(&mut app);
    assert_eq!(app.tabs[0].info.pages.len(), 1);
    let count = app
        .tabs
        .iter()
        .find(|t| t.name() == "later.pdf")
        .map(|t| t.info.pages.len());
    assert!(
        !wrong && count != Some(1),
        "the second document changed, remaining pages {count:?}"
    );
}

fn wait_for_edits(app: &mut App) {
    for _ in 0..1000 {
        for done in app.jobs.take() {
            app.take_done(done);
        }
        if !app.tabs.iter().any(|t| t.busy) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!app.tabs.iter().any(|t| t.busy), "edit timed out");
    for tab in &app.tabs {
        if tab.history.is_unsaved() {
            recovery::drop_copy(&tab.path);
        }
    }
}

#[test]
fn review_close_during_the_first_edit() {
    let (mut app, ctx) = new_app();
    open(&mut app, "still-editing.pdf");
    app.run(&ctx, Command::RotateRight);
    assert!(app.tab().unwrap().busy);
    let path = app.tab().unwrap().path.clone();
    app.run(&ctx, Command::CloseTab);
    let closed = app.tabs.is_empty();
    if closed {
        for _ in 0..1000 {
            if !app.jobs.take().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        recovery::drop_copy(&path);
    } else {
        wait_for_edits(&mut app);
    }
    assert!(!closed, "closed while change was pending without a prompt");
}

#[test]
fn review_late_save_preserves_newer_recovery() {
    let (mut app, _) = new_app();
    open(&mut app, "save-order.pdf");
    let t = app.tab_mut().unwrap();
    let rotate = Edit::Rotate {
        pages: vec![0],
        degrees: 90,
    };
    t.history
        .push(edit::apply(t.history.current(), &rotate).unwrap());
    let saved = t.history.current().clone();
    t.history.push(edit::apply(&saved, &rotate).unwrap());
    let (path, id) = (t.path.clone(), t.id);
    recovery::keep(&path, t.history.current(), None).unwrap();
    let exists = || recovery::left_over().iter().any(|(p, _)| p == &path);
    assert!(exists());
    app.take_done(Done::Saved {
        tab: id,
        path: path.clone(),
        bytes: saved,
        result: Ok(()),
    });
    let kept = exists();
    recovery::drop_copy(&path);
    assert!(app.tab().unwrap().history.is_unsaved());
    assert!(kept, "older save discarded recovery of a newer edit");
}

#[test]
fn review_find_discards_old_results() {
    let (mut app, _) = new_app();
    open(&mut app, "search.pdf");
    app.find.query = "old".into();
    let t = app.tab_mut().unwrap();
    let wanted = ("old".into(), false, t.id, t.version);
    let bytes = Arc::new(edit::extract(t.history.current(), &[0]).unwrap());
    t.history.push((*bytes).clone());
    t.refresh(DocInfo::read(&bytes).unwrap());
    app.take_done(Done::Found {
        wanted,
        hits: vec![(1, Default::default())],
    });
    assert!(app.find.hits.is_empty(), "accepted a hit on a deleted page");
}

fn draft(name: &str) -> (App, egui::Context) {
    use bear_pdf_core::{
        fields::{NewField, NewKind},
        geometry::{Point, Rect},
    };
    let (mut app, ctx) = new_app();
    open(&mut app, name);
    let t = app.tab_mut().unwrap();
    let field = NewField {
        name: "Name".into(),
        kind: NewKind::Text,
    };
    let area = Rect::from_corners(Point::new(1., 1.), Point::new(29., 20.));
    let bytes = Arc::new(
        edit::apply(
            t.history.current(),
            &Edit::AddField {
                page: 0,
                area,
                field,
            },
        )
        .unwrap(),
    );
    t.history = bear_pdf_core::history::History::opened(bytes.clone());
    t.refresh(DocInfo::read(&bytes).unwrap());
    app.view = crate::tools::View::Forms;
    app.tools.tool = crate::tools::Tool::Fill;
    frame(&mut app, &ctx, vec![]);
    let label = locate(&frame(&mut app, &ctx, vec![]), "Name · page 1");
    click(
        &mut app,
        &ctx,
        label + egui::vec2(0., 26.),
        PointerButton::Primary,
    );
    frame(&mut app, &ctx, vec![Event::Text("Ada".into())]);
    assert!(
        app.typed.values().any(|v| v == "Ada"),
        "text must be entered in an actual field"
    );
    let output = frame(&mut app, &ctx, vec![]);
    locate(&output, &format!("• {name}"));
    assert!(ctx.egui_wants_keyboard_input());
    (app, ctx)
}

#[test]
fn review_close_with_focused_form_draft() {
    let (mut app, ctx) = draft("closing-form.pdf");
    app.run(&ctx, Command::CloseTab);
    assert!(!app.tabs.is_empty(), "the field draft was silently dropped");
    wait_for_edits(&mut app);
    assert!(matches!(app.dialog, Some(Dialog::ConfirmClose(_))));
    assert_eq!(app.tabs[0].info.fields[0].1.value, "Ada");
}

#[test]
fn review_undo_also_refreshes_the_form_panel() {
    let (mut app, ctx) = draft("undo-form.pdf");
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    frame(&mut app, &ctx, vec![]);
    wait_for_edits(&mut app);
    assert_eq!(app.tab().unwrap().info.fields[0].1.value, "Ada");
    app.find.hits.push((0, Default::default()));
    app.run(&ctx, Command::Undo);
    assert!(app.find.hits.is_empty());
    wait_for_edits(&mut app);
    assert_eq!(app.tab().unwrap().info.fields[0].1.value, "");
    let rendered = frame(&mut app, &ctx, vec![]);
    let stale = rendered
        .shapes
        .iter()
        .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()=="Ada"));
    assert!(!stale, "the panel still draws the undone value");
    app.run(&ctx, Command::Redo);
    wait_for_edits(&mut app);
    assert_eq!(app.tab().unwrap().info.fields[0].1.value, "Ada");
}

#[test]
fn review_recovery_remembers_an_absolute_destination() {
    let (mut app, _) = new_app();
    let rel = PathBuf::from(format!("bear-review-relative-{}.pdf", std::process::id()));
    let data = Arc::new(include_bytes!("../../../../integration/sample.pdf").to_vec());
    let info = DocInfo::read(&data).unwrap();
    app.take_done(Done::Read {
        path: rel.clone(),
        result: Ok((data.clone(), info)),
        recovered: false,
        password: None,
    });
    let path = &app.tab().unwrap().path;
    recovery::keep(path, &data, None).unwrap();
    let restored = recovery::left_over()
        .into_iter()
        .find(|(p, _)| p.file_name() == rel.file_name())
        .unwrap()
        .0;
    recovery::drop_copy(path);
    assert!(
        restored.is_absolute(),
        "recovery target depends on the directory at next launch: {restored:?}"
    );
}

#[test]
fn review_background_completion_leaves_active_draft_intact() {
    let (mut app, _) = new_app();
    open(&mut app, "background.pdf");
    let first = app.tab_mut().unwrap();
    first.busy = true;
    let id = first.id;
    let base = first.history.current().clone();
    let change = Edit::Rotate {
        pages: vec![0],
        degrees: 90,
    };
    let rotated = edit::apply(&base, &change).unwrap();
    let info = DocInfo::read(&Arc::new(rotated.clone())).unwrap();
    open(&mut app, "foreground.pdf");
    app.tools.redactions.push((
        0,
        bear_pdf_core::geometry::Rect {
            x0: 2.,
            x1: 8.,
            y0: 2.,
            y1: 8.,
        },
    ));
    app.take_done(Done::Changed {
        tab: id,
        base,
        change,
        result: Ok((rotated, info)),
    });
    assert_eq!(app.tab().unwrap().name(), "foreground.pdf");
    assert_eq!(
        app.tools.redactions.len(),
        1,
        "finishing the first tab cleared the second tab's pending mark"
    );
}

#[test]
fn review_stale_confirmations_and_file_pickers_are_cancelled() {
    let (mut app, ctx) = new_app();
    open(&mut app, "stale.pdf");
    let old = app.tabs[0].revision();
    app.run(&ctx, Command::DeletePages);
    let question = app.dialog.take().unwrap();
    app.tabs[0].version += 1;
    answer(&mut app, &ctx, question, Answer::Yes);
    assert!(!app.tabs[0].busy);
    let change = Edit::DeletePages { pages: vec![0] };
    answer(
        &mut app,
        &ctx,
        Dialog::BreakSignature(old, change),
        Answer::Yes,
    );
    assert!(!app.tabs[0].may_break);
    app.take_done(Done::Picked {
        what: crate::jobs::Pick::InsertFile(old, 1),
        paths: vec![PathBuf::from("../../integration/sample.pdf")],
    });
    assert!(!app.tabs[0].busy);
}

mod saving;
