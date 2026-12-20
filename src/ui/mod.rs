pub mod categories;
pub mod controls;
pub mod settings;
pub mod sidebar;
pub mod sound_editor;
pub mod soundboard;

use crate::models::Theme;
use egui::{Color32, Context, CornerRadius, Margin, Stroke, Visuals};

/// Top-level pages reachable from the sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Page {
    Soundboard,
    Categories,
    Settings,
    About,
}

/// Which sounds the soundboard page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    All,
    Favorites,
    Category(String),
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub danger: Color32,
    pub success: Color32,
    pub warning: Color32,
}

pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Dark => Palette {
            bg: Color32::from_rgb(0x14, 0x16, 0x1c),
            panel: Color32::from_rgb(0x1a, 0x1d, 0x26),
            card: Color32::from_rgb(0x22, 0x26, 0x32),
            card_hover: Color32::from_rgb(0x2c, 0x31, 0x41),
            border: Color32::from_rgb(0x33, 0x39, 0x4a),
            text: Color32::from_rgb(0xe8, 0xea, 0xf2),
            muted: Color32::from_rgb(0x8d, 0x95, 0xab),
            accent: Color32::from_rgb(0x6c, 0x8c, 0xff),
            danger: Color32::from_rgb(0xe3, 0x54, 0x5f),
            success: Color32::from_rgb(0x2e, 0xb8, 0x72),
            warning: Color32::from_rgb(0xf0, 0xa8, 0x30),
        },
        Theme::Midnight => Palette {
            bg: Color32::from_rgb(0x0b, 0x12, 0x20),
            panel: Color32::from_rgb(0x10, 0x1a, 0x2e),
            card: Color32::from_rgb(0x17, 0x24, 0x3e),
            card_hover: Color32::from_rgb(0x20, 0x32, 0x55),
            border: Color32::from_rgb(0x2a, 0x3e, 0x66),
            text: Color32::from_rgb(0xe6, 0xf0, 0xf8),
            muted: Color32::from_rgb(0x86, 0x9c, 0xba),
            accent: Color32::from_rgb(0x4f, 0xd1, 0xc5),
            danger: Color32::from_rgb(0xef, 0x62, 0x62),
            success: Color32::from_rgb(0x3d, 0xd5, 0x8a),
            warning: Color32::from_rgb(0xff, 0xb7, 0x4d),
        },
    }
}

/// Applies the dark theme to egui. Called once at startup and whenever the theme changes.
pub fn apply_theme(ctx: &Context, theme: Theme) {
    let p = palette(theme);
    let mut visuals = Visuals::dark();
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.panel;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.extreme_bg_color = p.card;
    visuals.faint_bg_color = p.card;
    visuals.code_bg_color = p.card;
    visuals.override_text_color = Some(p.text);
    visuals.widgets.noninteractive.bg_fill = p.panel;
    visuals.widgets.noninteractive.weak_bg_fill = p.panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.muted);
    visuals.widgets.inactive.bg_fill = p.card;
    visuals.widgets.inactive.weak_bg_fill = p.card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.bg_fill = p.card_hover;
    visuals.widgets.hovered.weak_bg_fill = p.card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.55);
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(8);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.slider_width = 140.0;
    ctx.set_style(style);
}

/// RGB bytes from the model to an egui colour.
pub fn rgb(color: [u8; 3]) -> Color32 {
    Color32::from_rgb(color[0], color[1], color[2])
}

/// Linear blend between two opaque colours.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(lerp(a.r(), b.r()), lerp(a.g(), b.g()), lerp(a.b(), b.b()))
}

fn on_accent() -> Color32 {
    Color32::from_rgb(0x0b, 0x10, 0x1e)
}

pub fn primary_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> bool {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .color(on_accent())
                .strong()
                .size(13.5),
        )
        .fill(p.accent)
        .stroke(Stroke::NONE)
        .corner_radius(8)
        .min_size(egui::vec2(0.0, 32.0)),
    )
    .clicked()
}

pub fn secondary_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> bool {
    ui.add(
        egui::Button::new(egui::RichText::new(label).color(p.text).size(13.0))
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(8)
            .min_size(egui::vec2(0.0, 30.0)),
    )
    .clicked()
}

pub fn danger_button(ui: &mut egui::Ui, p: &Palette, label: &str) -> bool {
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .color(Color32::WHITE)
                .strong()
                .size(13.5),
        )
        .fill(p.danger)
        .stroke(Stroke::NONE)
        .corner_radius(8)
        .min_size(egui::vec2(0.0, 32.0)),
    )
    .clicked()
}

/// Small rounded toggle used for filter chips and theme choices.
pub fn pill_button(ui: &mut egui::Ui, p: &Palette, label: &str, selected: bool) -> bool {
    let text = if selected {
        egui::RichText::new(label)
            .color(on_accent())
            .strong()
            .size(12.5)
    } else {
        egui::RichText::new(label).color(p.text).size(12.5)
    };
    ui.add(
        egui::Button::new(text)
            .fill(if selected { p.accent } else { p.card })
            .stroke(if selected {
                Stroke::NONE
            } else {
                Stroke::new(1.0_f32, p.border)
            })
            .corner_radius(14)
            .min_size(egui::vec2(0.0, 28.0)),
    )
    .clicked()
}

pub fn page_header(ui: &mut egui::Ui, p: &Palette, title: &str, subtitle: &str) {
    ui.label(egui::RichText::new(title).size(24.0).strong().color(p.text));
    if !subtitle.is_empty() {
        ui.label(egui::RichText::new(subtitle).size(13.0).color(p.muted));
    }
}

/// Rounded settings card with a section title.
pub fn section(ui: &mut egui::Ui, p: &Palette, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(title).size(15.0).strong().color(p.text));
            ui.add_space(8.0);
            add(ui);
        });
    ui.add_space(12.0);
}
