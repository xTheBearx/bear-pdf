//! Exercise the update dialog offline, without running a real installer.

use super::*;

fn manual() -> Stage {
    Stage::Found(Release {
        version: Version::current(),
        package: None,
    })
}

#[test]
fn manual_updates_open_the_displayed_release_and_keep_the_dialog_open() {
    let ctx = Context::default();
    let mut updates = Updates(manual());
    let actions = updates.0.words().2;
    assert!(actions[0] == (Choice::Notes, "Release notes"));
    assert!(!actions.iter().any(|(action, _)| *action == Choice::Install));

    let mut output = ctx.run_ui(Default::default(), |_| {
        assert!(updates.choose(Choice::Notes, &ctx));
    });
    output.textures_delta.clear();
    let version = env!("CARGO_PKG_VERSION");
    let expected = format!("https://github.com/xTheBearx/bear-pdf/releases/tag/v{version}");
    assert!(output.platform_output.commands.iter().any(|command| {
        matches!(command, egui::OutputCommand::OpenUrl(link) if link.url == expected)
    }));
    assert!(matches!(updates.0, Stage::Found(_)));
}

#[test]
fn cancelled_checks_and_failed_verification_never_offer_install() {
    let ctx = Context::default();
    let (_send, coming) = channel();
    let mut updates = Updates(Stage::Looking(coming));
    assert!(!updates.choose(Choice::Close, &ctx));
    let error = Stage::Failed("Invalid signature.".into());
    let (title, _, actions) = error.words();
    assert!(title.contains("Invalid signature."));
    assert!(actions == [(Choice::Again, "Try again"), (Choice::Close, "Close")]);
}

#[test]
fn download_can_be_cancelled_during_verification() {
    let progress = Arc::new(Progress::default());
    let (_send, coming) = channel();
    let mut updates = Updates(Stage::Working(Version::current(), progress.clone(), coming));
    assert!(updates.0.words().0.contains("Downloading"));
    progress.total.store(32, Relaxed);
    progress.done.store(32, Relaxed);
    let (title, _, actions) = updates.0.words();
    assert!(title.contains("Verifying"));
    assert!(actions == [(Choice::Close, "Cancel")]);
    assert!(!updates.choose(Choice::Close, &Context::default()));
    assert!(!progress.cancel(), "the first click already cancelled");
}

#[test]
fn worker_exit_becomes_an_error_without_waiting_forever() {
    let (send, coming) = channel::<Result<()>>();
    assert!(receive(&coming).is_none());
    drop(send);
    let failure = receive(&coming).unwrap().unwrap_err();
    assert!(failure.contains("stopped"));
}

#[test]
fn empty_and_finished_states_render_in_both_themes() {
    let ctx = Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), vec![]);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.set_theme(theme);
        for stage in [
            Stage::Latest,
            manual(),
            Stage::Done(Version::current(), Step::Drag),
            Stage::Failed("Invalid signature.".into()),
        ] {
            app.updates = Some(Updates(stage));
            let mut output = ctx.run_ui(Default::default(), |_| show(&mut app, &ctx));
            output.textures_delta.clear();
            assert!(app.updates.is_some());
            assert!(!output.shapes.is_empty());
        }
    }
}
