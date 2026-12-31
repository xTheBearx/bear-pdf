//! The colours, sizes and fonts of the Bear design, read from `assets/tokens.json`.

use std::sync::Arc;

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke};

const TOKENS: &str = include_str!("../../../assets/tokens.json");

/// The colours of one theme, by their names in the design.
#[derive(Clone, Copy)]
pub struct Palette {
    pub window: Color32,
    pub panel: Color32,
    pub chrome: Color32,
    pub tab_bar: Color32,
    pub border: Color32,
    pub divider: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub disabled: Color32,
    pub name: Color32,
    pub accent: Color32,
    pub selection: Color32,
    /// Behind a row under the pointer.
    pub hover: Color32,
    pub on_selection: Color32,
    pub button: Color32,
    pub button_border: Color32,
    pub button_hover: Color32,
    pub button_down: Color32,
    pub chosen: Color32,
    pub chosen_bg: Color32,
    pub on_chosen: Color32,
    pub toggle_bg: Color32,
    pub on_toggle: Color32,
    pub warn: Color32,
    pub fail: Color32,
}

fn hex(text: &str) -> Color32 {
    let value = u32::from_str_radix(text.trim_start_matches('#'), 16).unwrap_or(0);
    let [_, r, g, b] = value.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn tokens() -> serde_json::Value {
    serde_json::from_str(TOKENS).unwrap_or_default()
}

impl Palette {
    fn read(theme: &str) -> Self {
        let all = tokens();
        let c = |name: &str| hex(all["colors"][theme][name].as_str().unwrap_or("#ff00ff"));
        Self {
            window: c("window"),
            panel: c("panel"),
            chrome: c("chrome"),
            tab_bar: c("tab-bar"),
            border: c("border"),
            divider: c("divider"),
            text: c("text"),
            muted: c("muted"),
            disabled: c("disabled"),
            name: c("name"),
            accent: c("accent"),
            selection: c("selection"),
            hover: c("hover"),
            on_selection: c("on-selection"),
            button: c("button"),
            button_border: c("button-border"),
            button_hover: c("button-hover"),
            button_down: c("button-down"),
            chosen: c("chosen"),
            chosen_bg: c("chosen-bg"),
            on_chosen: c("on-chosen"),
            toggle_bg: c("toggle-bg"),
            on_toggle: c("on-toggle"),
            warn: c("warn"),
            fail: c("fail"),
        }
    }
}

/// The two palettes and the sizes.
#[derive(Clone)]
pub struct Theme {
    dark: Palette,
    light: Palette,
    sizes: Arc<serde_json::Value>,
}

impl Theme {
    /// Loads the tokens and sets up the fonts and both egui themes.
    pub fn install(ctx: &egui::Context) -> Self {
        let theme = Self {
            dark: Palette::read("dark"),
            light: Palette::read("light"),
            sizes: Arc::new(tokens()["sizes"].clone()),
        };
        ctx.set_fonts(fonts());
        theme.style(ctx, egui::Theme::Dark, &theme.dark);
        theme.style(ctx, egui::Theme::Light, &theme.light);
        theme
    }

    pub fn palette(&self, ctx: &egui::Context) -> Palette {
        match ctx.theme() {
            egui::Theme::Dark => self.dark,
            egui::Theme::Light => self.light,
        }
    }

    pub fn size(&self, name: &str) -> f32 {
        self.sizes[name].as_f64().unwrap_or(0.0) as f32
    }

    fn style(&self, ctx: &egui::Context, which: egui::Theme, p: &Palette) {
        let mut visuals = match which {
            egui::Theme::Dark => egui::Visuals::dark(),
            egui::Theme::Light => egui::Visuals::light(),
        };
        let square = CornerRadius::ZERO;
        let control = CornerRadius::same(self.size("radius-control") as u8);
        visuals.panel_fill = p.chrome;
        visuals.window_fill = p.panel;
        visuals.window_stroke = Stroke::new(1.0, p.border);
        visuals.window_corner_radius = square;
        visuals.menu_corner_radius = square;
        visuals.window_shadow = egui::Shadow::NONE;
        visuals.popup_shadow = egui::Shadow::NONE;
        visuals.extreme_bg_color = p.panel;
        visuals.selection.bg_fill = p.selection;
        visuals.selection.stroke = Stroke::new(1.0, p.on_selection);
        visuals.hyperlink_color = p.accent;
        visuals.warn_fg_color = p.warn;
        visuals.error_fg_color = p.fail;
        let w = &mut visuals.widgets;
        for state in [
            &mut w.noninteractive,
            &mut w.inactive,
            &mut w.hovered,
            &mut w.active,
            &mut w.open,
        ] {
            state.corner_radius = control;
            state.fg_stroke = Stroke::new(1.0, p.text);
            state.expansion = 0.0;
        }
        w.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        w.noninteractive.bg_fill = p.panel;
        for (state, fill, line) in [
            (&mut w.inactive, p.button, p.button_border),
            (&mut w.hovered, p.button_hover, p.button_border),
            (&mut w.active, p.button_down, p.accent),
            (&mut w.open, p.button_hover, p.button_border),
        ] {
            state.bg_fill = fill;
            state.weak_bg_fill = fill;
            state.bg_stroke = Stroke::new(1.0, line);
        }
        ctx.set_visuals_of(which, visuals);
        ctx.style_mut_of(which, |style| self.spacing(style));
    }

    fn spacing(&self, style: &mut egui::Style) {
        let gap = self.size("gap");
        style.spacing.item_spacing = egui::vec2(gap, gap);
        style.spacing.button_padding = egui::vec2(self.size("bar-button-pad"), 3.0);
        style.spacing.interact_size.y = self.size("menu-row");
        style.animation_time = 0.0;
        // Solid bars with a handle, and no fading at the edges: the design is flat.
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = self.size("scroll-bar");
        style.spacing.scroll.handle_min_length = self.size("scroll-handle-min");
        style.spacing.scroll.fade.strength = 0.0;
        use egui::TextStyle::{Body, Button, Heading, Monospace, Small};
        style.text_styles = [
            (Body, FontId::proportional(12.0)),
            (Button, FontId::proportional(12.0)),
            (Small, FontId::proportional(11.0)),
            (Heading, semibold(15.0)),
            (Monospace, FontId::monospace(12.0)),
        ]
        .into();
    }
}

/// Inter at its semibold weight.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, data: &'static [u8], family: FontFamily| {
        fonts
            .font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(data)));
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, name.to_string());
    };
    add(
        "inter",
        include_bytes!("../../../assets/fonts/Inter-Regular.ttf"),
        FontFamily::Proportional,
    );
    add(
        "mono",
        include_bytes!("../../../assets/fonts/JetBrainsMonoNL-Regular.ttf"),
        FontFamily::Monospace,
    );
    add(
        "inter-semibold",
        include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf"),
        FontFamily::Name("semibold".into()),
    );
    // Fall back to the other faces for signs Inter lacks.
    let rest = fonts.families[&FontFamily::Proportional][1..].to_vec();
    if let Some(list) = fonts.families.get_mut(&FontFamily::Name("semibold".into())) {
        list.extend(rest);
    }
    fonts
}
