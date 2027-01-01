//! Verify what egui actually paints on each half of a split toolbar button.

use super::{Face, SplitButton, Theme};
use egui::epaint::RectShape;
use egui::{Context, Event, PointerButton, Pos2, RawInput, Shape};

fn selected_tool() -> SplitButton<'static> {
    SplitButton {
        face: Face {
            icon: &[],
            words: "Shape",
        },
        action: "Ellipse",
        selected: Some(true),
        enabled: true,
        menu_enabled: true,
    }
}

struct Preview {
    ctx: Context,
    theme: Theme,
}

impl Preview {
    fn new(mode: egui::Theme, scale: f32) -> Self {
        let ctx = Context::default();
        ctx.set_pixels_per_point(scale);
        ctx.set_theme(mode);
        let theme = Theme::install(&ctx);
        Self { ctx, theme }
    }

    fn frame(&self, events: Vec<Event>) -> [RectShape; 2] {
        let input = RawInput {
            events,
            ..Default::default()
        };
        let mut output = self.ctx.run_ui(input, |ui| {
            selected_tool().show(ui, &self.theme, |ui, _| {
                ui.label("Ellipse");
            });
        });
        output.textures_delta.clear();
        let mut parts = output
            .shapes
            .into_iter()
            .filter_map(|paint| match paint.shape {
                Shape::Rect(r) if r.rect.height() == 46.0 => Some(r),
                _ => None,
            })
            .collect::<Vec<_>>();
        parts.sort_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
        parts.try_into().expect("two toolbar segments")
    }
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

#[test]
fn only_the_pointed_part_lights_up_in_both_themes_and_scales() {
    for mode in [egui::Theme::Light, egui::Theme::Dark] {
        for scale in [1.0, 2.0] {
            let preview = Preview::new(mode, scale);
            let [left, right] = preview.frame(vec![]);
            let p = preview.theme.palette(&preview.ctx);
            assert_eq!((left.fill, right.fill), (p.toggle_bg, p.button));
            assert_eq!(left.rect.right() - right.rect.left(), 1.0);
            assert_eq!(left.corner_radius.ne, 0);
            assert_eq!(right.corner_radius.sw, 0);
            let point = Event::PointerMoved(left.rect.center());
            let [lit, idle] = preview.frame(vec![point]);
            assert_eq!(lit.stroke.color, p.accent);
            assert_eq!((lit.fill, idle.fill), (p.button_hover, p.button));
            let point = Event::PointerMoved(right.rect.center());
            let [idle, lit] = preview.frame(vec![point]);
            assert_eq!(lit.stroke.color, p.accent);
            assert_eq!((idle.fill, lit.fill), (p.toggle_bg, p.button_hover));
        }
    }
}

#[test]
fn the_arrow_stays_pressed_until_the_menu_closes() {
    let preview = Preview::new(egui::Theme::Dark, 1.0);
    let [_, arrow] = preview.frame(vec![]);
    let p = preview.theme.palette(&preview.ctx);
    let at = arrow.rect.center();
    for events in [
        vec![Event::PointerMoved(at), press(at, true)],
        vec![press(at, false)],
        vec![Event::PointerGone],
    ] {
        let [left, right] = preview.frame(events);
        assert_eq!((left.fill, right.fill), (p.toggle_bg, p.button_down));
    }
    preview.frame(vec![Event::PointerMoved(at), press(at, true)]);
    preview.frame(vec![press(at, false)]);
    let [left, right] = preview.frame(vec![Event::PointerGone]);
    assert_eq!((left.fill, right.fill), (p.toggle_bg, p.button));
}
