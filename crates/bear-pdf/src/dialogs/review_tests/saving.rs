//! Save, close and quit while a form or document edit is pending.

use super::*;

fn test_folder() -> PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "bear-review-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&folder).unwrap();
    folder
}

fn finish_jobs(app: &mut App) {
    for _ in 0..1000 {
        for done in app.jobs.take() {
            app.take_done(done);
        }
        if !app.tabs.iter().any(|t| t.working()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("jobs timed out");
}

#[test]
fn review_save_waits_for_focused_field() {
    let (mut app, ctx) = draft("save-form.pdf");
    let folder = test_folder();
    let path = folder.join("saved.pdf");
    app.tab_mut().unwrap().path = path.clone();
    app.run(&ctx, Command::Save);
    finish_jobs(&mut app);
    let bytes = Arc::new(std::fs::read(&path).unwrap());
    let saved = DocInfo::read(&bytes).unwrap();
    assert_eq!(saved.fields[0].1.value, "Ada");
    assert!(!app.tabs[0].history.is_unsaved());
    assert!(app.typed.is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn review_switch_tabs_waits_for_form_commit() {
    let (mut app, _) = draft("switch-form.pdf");
    open(&mut app, "next.pdf");
    assert_eq!(app.active, 0);
    wait_for_edits(&mut app);
    assert_eq!(app.active, 1);
    assert_eq!(app.tabs[0].info.fields[0].1.value, "Ada");
    assert!(app.typed.is_empty());
}

#[test]
fn review_failed_field_edit_retains_draft_and_cancels_close() {
    let (mut app, ctx) = draft("failed-edit.pdf");
    let t = &mut app.tabs[0];
    let change = Edit::FillField {
        id: t.info.fields[0].1.id,
        value: "Ada".into(),
    };
    t.busy = true;
    let tab = t.id;
    let base = t.history.current().clone();
    app.run(&ctx, Command::CloseTab);
    app.take_done(Done::Changed {
        tab,
        base,
        change,
        result: Err(bear_pdf_core::Error::Refused("Cannot write field")),
    });
    assert!(app.typed.values().any(|s| s == "Ada"));
    assert!(app.tabs[0].after_edit.is_none());
    assert!(matches!(app.dialog, Some(Dialog::Error(_))));
}

#[test]
fn review_pending_edit_survives_close_others_and_window_close() {
    let (mut app, ctx) = new_app();
    open(&mut app, "working.pdf");
    app.run(&ctx, Command::RotateLeft);
    open(&mut app, "keep.pdf");
    app.run(&ctx, Command::CloseOthers);
    assert_eq!(app.tabs.len(), 2);
    let mut input = egui::RawInput::default();
    input
        .viewports
        .get_mut(&egui::ViewportId::ROOT)
        .unwrap()
        .events
        .push(egui::ViewportEvent::Close);
    let mut out = ctx.run_ui(input, |ui| app.handle_close(ui.ctx()));
    out.textures_delta.clear();
    let root = &out.viewport_output[&egui::ViewportId::ROOT];
    assert!(root.commands.contains(&egui::ViewportCommand::CancelClose));
    wait_for_edits(&mut app);
    ctx.run_ui(Default::default(), |ui| app.handle_close(ui.ctx()))
        .textures_delta
        .clear();
    assert!(matches!(app.dialog, Some(Dialog::ConfirmQuit)));
    assert!(app.tabs[0].history.is_unsaved());
}

#[test]
fn review_save_failure_does_not_close_or_erase_recovery() {
    let (mut app, ctx) = new_app();
    open(&mut app, "failed-close.pdf");
    let folder = test_folder();
    let path = folder.join("no-subfolder").join("file.pdf");
    let t = &mut app.tabs[0];
    t.path = path.clone();
    t.history.mark_unsaved();
    recovery::keep(&path, t.history.current(), None).unwrap();
    app.run(&ctx, Command::CloseTab);
    let question = app.dialog.take().unwrap();
    answer(&mut app, &ctx, question, Answer::Yes);
    finish_jobs(&mut app);
    assert!(app.tabs[0].history.is_unsaved());
    assert!(app.tabs[0].saving.is_none());
    assert!(matches!(app.dialog, Some(Dialog::Error(_))));
    assert!(recovery::left_over().iter().any(|(p, _)| p == &path));
    recovery::drop_copy(&path);
    std::fs::remove_dir(folder).unwrap();
}

#[test]
fn review_cancel_save_as_retains_the_recovered_tab() {
    let (mut app, _) = new_app();
    open(&mut app, "legacy.pdf");
    let t = &mut app.tabs[0];
    t.path = "legacy.pdf".into();
    t.history.mark_unsaved();
    t.saving = Some(crate::pending::Saving::new(t.revision(), true));
    let tab = t.id;
    app.quitting = true;
    app.take_done(Done::SaveAs { tab, path: None });
    assert!(app.tabs[0].history.is_unsaved());
    assert!(app.tabs[0].saving.is_none());
    assert!(!app.quitting);
}

#[test]
fn review_real_save_of_older_bytes_keeps_the_newer_revision() {
    let (mut app, _) = new_app();
    open(&mut app, "saving.pdf");
    let folder = test_folder();
    let path = folder.join("save.pdf");
    let t = &mut app.tabs[0];
    t.path = path.clone();
    t.history.mark_unsaved();
    let tab = t.id;
    let original = t.history.current().clone();
    app.save_tab(tab, false, true);
    assert!(!app.can_change());
    assert!(!app.enabled(Command::Save));
    let next = edit::extract(&original, &[0]).unwrap();
    app.tabs[0].history.push(next.clone());
    recovery::keep(&path, &next, None).unwrap();
    finish_jobs(&mut app);
    assert_eq!(std::fs::read(&path).unwrap(), *original);
    assert!(app.tabs[0].history.is_unsaved());
    let copy = recovery::left_over()
        .into_iter()
        .find(|(p, _)| p == &path)
        .unwrap()
        .1;
    assert_eq!(std::fs::read(copy).unwrap(), next);
    recovery::drop_copy(&path);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn review_save_when_closing_finishes_the_close() {
    let (mut app, ctx) = new_app();
    open(&mut app, "close-save.pdf");
    let folder = test_folder();
    let path = folder.join("report.pdf");
    let t = app.tab_mut().unwrap();
    t.path = path.clone();
    t.history.mark_unsaved();
    app.run(&ctx, Command::CloseTab);
    let question = app.dialog.take().unwrap();
    assert!(matches!(question, Dialog::ConfirmClose(_)));
    answer(&mut app, &ctx, question, Answer::Yes);
    finish_jobs(&mut app);
    assert!(path.exists());
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&folder).unwrap();
    assert!(app.tabs.is_empty(), "saved successfully but did not close");
}

#[test]
fn review_save_as_does_not_overwrite_another_open_file() {
    let (mut app, _) = new_app();
    open(&mut app, "source.pdf");
    open(&mut app, "existing.pdf");
    let path = app.tabs[1].path.clone();
    let t = &mut app.tabs[0];
    t.history.mark_unsaved();
    t.saving = Some(crate::pending::Saving::new(t.revision(), true));
    let tab = t.id;
    app.take_done(Done::SaveAs {
        tab,
        path: Some(path),
    });
    assert!(matches!(app.dialog, Some(Dialog::Error(_))));
    assert!(app.tabs[0].history.is_unsaved());
    assert!(!app.tabs[0].working());
    assert_eq!(app.tabs[0].name(), "source.pdf");
}

#[test]
fn review_save_all_waits_for_every_file() {
    let (mut app, ctx) = new_app();
    let folder = test_folder();
    for name in ["one.pdf", "two.pdf"] {
        open(&mut app, name);
        let tab = app.tab_mut().unwrap();
        tab.path = folder.join(name);
        tab.history.mark_unsaved();
    }
    answer(&mut app, &ctx, Dialog::ConfirmQuit, Answer::Yes);
    assert!(app.tabs[0].working());
    assert!(!app.tabs[1].working());
    finish_jobs(&mut app);
    app.handle_close(&ctx);
    assert!(app.tabs[1].working());
    finish_jobs(&mut app);
    for tab in &app.tabs {
        assert!(!app.needs_attention(tab));
        assert_eq!(std::fs::read(&tab.path).unwrap(), **tab.history.current());
    }
    std::fs::remove_dir_all(folder).unwrap();
}
