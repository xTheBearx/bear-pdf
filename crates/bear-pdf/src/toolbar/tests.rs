//! Exercise split actions and their menus in the page bar with headless egui.

use super::{App, Command, Group, Tool, View, entries};
use crate::{bars, dialogs::Dialog, doc::DocInfo, tab::Tab};
use bear_pdf_core::{edit::Edit, pictures, verify};
use egui::accesskit::{HasPopup, Node, TreeUpdate};
use egui::{Context, Event, Key, PointerButton, Popup, Pos2, Rect, pos2, vec2};
use std::sync::Arc;

struct Bar {
    app: App,
    ctx: Context,
    width: f32,
    draw: fn(&mut App, &mut egui::Ui),
}

impl Bar {
    fn new(view: View) -> Self {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let creation = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = App::new(&creation, vec![]);
        app.dialog = None;
        let png = include_bytes!("../../../../packaging/bear-pdf-64.png");
        let bytes = pictures::to_pdf(&[png.to_vec(), png.to_vec()]).unwrap();
        let bytes = Arc::new(bytes);
        let info = DocInfo::read(&bytes).unwrap();
        app.tabs.push(Tab::new(1, "tools.pdf".into(), bytes, info));
        app.show(view);
        Self {
            app,
            ctx,
            width: 940.0,
            draw: bars::page_bar,
        }
    }

    fn frame(&mut self, events: impl IntoIterator<Item = Event>) -> TreeUpdate {
        let size = vec2(self.width, 640.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let draw = self.draw;
        let mut output = self.ctx.run_ui(input, |ui| draw(&mut self.app, ui));
        output.textures_delta.clear();
        output.platform_output.accesskit_update.unwrap()
    }

    fn pointer(&mut self, pos: Pos2, pressed: bool) {
        self.frame([Event::PointerMoved(pos)]);
        self.frame([Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]);
    }

    fn click(&mut self, pos: Pos2) {
        self.pointer(pos, true);
        self.pointer(pos, false);
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame([Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            }]);
        }
    }

    #[track_caller]
    fn check_focus(&mut self, label: &str) {
        let tree = self.frame([]);
        let focus = tree.nodes.iter().find(|(id, _)| *id == tree.focus);
        assert_eq!(focus.and_then(|(_, node)| node.label()), Some(label));
    }

    fn open(&self) -> bool {
        Popup::is_any_open(&self.ctx)
    }

    fn check_group(&mut self, name: &str, members: &[Command]) {
        let tree = self.frame([]);
        let action = bounds(&tree, members[0].words());
        let title = format!("{name} menu");
        let arrow = bounds(&tree, &title);
        let menu = button(&tree, &title);
        assert_eq!(menu.has_popup(), Some(HasPopup::Menu));
        assert_eq!(menu.is_expanded(), Some(false));
        assert_eq!(action.y_range(), arrow.y_range(), "{name}");
        assert_eq!(action.right(), arrow.left(), "{name}");
        assert_eq!(arrow.width(), 24.0, "{name}");
        assert!(arrow.right() <= self.width, "{name}");
        let before = self.app.tools.tool;
        self.click(arrow.center_top() + vec2(0.0, 4.0));
        assert!(self.open(), "{name}");
        assert_eq!(self.app.tools.tool, before, "{name}");
        let open = self.frame([]);
        assert_eq!(button(&open, &title).is_expanded(), Some(true));
        let last = members.last().unwrap().words();
        assert!(!button(&open, last).is_disabled(), "{name}");
        self.key(Key::Escape);
        assert_eq!(button(&self.frame([]), &title).is_expanded(), Some(false));
    }
}

// Drive the actual hit targets, including in a wrapped toolbar.
fn button<'a>(tree: &'a TreeUpdate, label: &str) -> &'a Node {
    tree.nodes
        .iter()
        .map(|(_, node)| node)
        .filter(|node| node.role() == egui::Role::Button)
        .find(|node| node.label() == Some(label))
        .unwrap_or_else(|| panic!("missing button {label}"))
}

fn bounds(tree: &TreeUpdate, label: &str) -> Rect {
    let r = button(tree, label).bounds().unwrap();
    let min = pos2(r.x0 as f32, r.y0 as f32);
    let max = pos2(r.x1 as f32, r.y1 as f32);
    Rect::from_min_max(min, max)
}

#[test]
fn every_group_keeps_its_arrow_attached_when_wrapping() {
    let mut bar = Bar::new(View::Edit);
    bar.width = 260.0;
    let mut groups = vec![];
    for view in View::ALL {
        bar.app.show(view);
        for &entry in entries(view) {
            let Group(name, members) = entry else {
                continue;
            };
            groups.push(name);
            bar.check_group(name, members);
        }
    }
    let expected = [
        "Text",
        "Shape",
        "Rotate",
        "Move",
        "New field",
        "Mark",
        "Note",
        "Revision",
    ];
    assert_eq!(groups, expected);
}

#[test]
fn icon_and_label_reuse_the_choice_and_only_the_arrow_opens_the_menu() {
    let mut bar = Bar::new(View::Edit);
    let arrow = bounds(&bar.frame([]), "Shape menu");
    bar.click(arrow.center_bottom() - vec2(0.0, 4.0));
    assert_eq!(bar.app.tools.tool, Tool::EditText);
    let ellipse = bounds(&bar.frame([]), "Ellipse");
    bar.click(ellipse.center());
    assert!(!bar.open());
    assert_eq!(bar.app.tools.tool, Tool::Ellipse);
    for height in [0.25, 0.75] {
        bar.app.run(&bar.ctx, Command::Use(Tool::AddText));
        let action = bounds(&bar.frame([]), "Ellipse");
        bar.click(action.lerp_inside(vec2(0.5, height)));
        assert_eq!(bar.app.tools.tool, Tool::Ellipse);
        assert!(!bar.open());
    }
}

#[test]
fn releasing_across_the_divider_cancels_even_a_small_motion() {
    let mut bar = Bar::new(View::Edit);
    let seam = bounds(&bar.frame([]), "Shape menu").left_center();
    for offset in [-1.0, 1.0] {
        bar.pointer(seam + vec2(offset, 0.0), true);
        bar.pointer(seam - vec2(offset, 0.0), false);
        assert!(!bar.open());
        assert_eq!(bar.app.tools.tool, Tool::EditText);
    }
}

#[test]
fn a_disabled_action_leaves_available_alternatives_reachable() {
    let mut bar = Bar::new(View::Pages);
    // Stop at confirmation so the test can inspect the edit without writing.
    bar.app.tabs[0].info.signatures.push(verify::Signature {
        state: verify::State::Unknown,
        signer: String::new(),
        when: String::new(),
        trust: None,
        stamp: None,
        key: vec![],
    });
    let tree = bar.frame([]);
    assert!(button(&tree, "Move page earlier").is_disabled());
    assert!(!button(&tree, "Move menu").is_disabled());
    let arrow = bounds(&tree, "Move menu");
    bar.click(arrow.left_center() - vec2(1.0, 0.0));
    assert!(!bar.open());
    bar.click(arrow.center());
    assert!(bar.open());
    let later = bounds(&bar.frame([]), "Move page later");
    bar.click(later.center());
    assert!(!bar.open());
    assert!(matches!(
        bar.app.dialog,
        Some(Dialog::BreakSignature(_, Edit::MovePage { from: 0, to: 1 }))
    ));
}

#[test]
fn neither_part_acts_while_a_page_edit_is_pending() {
    let mut bar = Bar::new(View::Pages);
    bar.app.tabs[0].busy = true;
    let tree = bar.frame([]);
    for label in ["Rotate left", "Rotate menu"] {
        assert!(button(&tree, label).is_disabled());
        bar.click(bounds(&tree, label).center());
        assert!(!bar.open());
    }
    bar.app.tabs[0].busy = false;
    bar.frame([]);
    bar.click(bounds(&tree, "Rotate menu").center());
    assert!(bar.open());
    bar.app.tabs[0].busy = true;
    bar.frame([]);
    assert!(!bar.open());
}

#[test]
fn keyboard_activation_distinguishes_action_and_menu() {
    let mut bar = Bar::new(View::Edit);
    bar.app.tools.take_up(Tool::Draw);
    bar.frame([]);
    bar.key(Key::Tab);
    bar.check_focus("Edit text");
    bar.key(Key::Enter);
    assert_eq!(bar.app.tools.tool, Tool::EditText);
    assert!(!bar.open());
    bar.key(Key::Tab);
    bar.check_focus("Text menu");
    bar.key(Key::Space);
    assert!(bar.open());
    bar.check_focus("Edit text");
    bar.key(Key::ArrowDown);
    bar.check_focus("Add text");
    bar.key(Key::Enter);
    assert!(!bar.open());
    assert_eq!(bar.app.tools.tool, Tool::AddText);
    bar.check_focus("Text menu");
}

#[test]
fn keyboard_skips_the_disabled_move_action_and_first_menu_row() {
    let mut bar = Bar::new(View::Pages);
    bar.frame([]);
    // Rotate action, Rotate menu, then the only enabled half of Move.
    for _ in 0..3 {
        bar.key(Key::Tab);
    }
    bar.check_focus("Move menu");
    bar.key(Key::Enter);
    assert!(bar.open());
    bar.check_focus("Move page later");
    bar.key(Key::ArrowUp);
    bar.check_focus("Move page later");
    bar.key(Key::Escape);
    bar.check_focus("Move menu");
    assert!(!bar.open());
    assert_eq!(bar.app.tabs[0].page, 0);
}

#[test]
fn escape_returns_to_the_arrow_without_discarding_pending_marks() {
    let mut bar = Bar::new(View::Edit);
    bar.draw = |app, ui| {
        eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
    };
    bar.app.tools.take_up(Tool::Redact);
    bar.app.tools.redactions.push((0, Default::default()));
    bar.frame([]);
    let arrow = bounds(&bar.frame([]), "Shape menu");
    bar.click(arrow.center());
    assert!(bar.open());
    bar.key(Key::Escape);
    assert!(!bar.open());
    bar.check_focus("Shape menu");
    assert_eq!(bar.app.tools.redactions.len(), 1);
}
