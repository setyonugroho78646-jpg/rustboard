//! Left navigation sidebar.

use crate::app::RustBoardApp;
use crate::ui::{palette, Filter, Page, Palette};
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText, Stroke};

pub fn show(app: &mut RustBoardApp, ctx: &egui::Context) {
    let p = palette(app.config.settings.theme);

    egui::SidePanel::left("sidebar")
        .exact_width(214.0)
        .resizable(false)
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .inner_margin(Margin::symmetric(12, 16)),
        )
        .show(ctx, |ui| {
            // Brand
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                ui.painter().circle_filled(rect.center(), 6.0, p.accent);
                ui.label(RichText::new("RustBoard").size(20.0).strong().color(p.text));
            });
            ui.label(
                RichText::new("Offline soundboard")
                    .size(11.5)
                    .color(p.muted),
            );
            ui.add_space(16.0);

            let total = app.config.sounds.len();
            let favorites = app.config.sounds.iter().filter(|s| s.favorite).count();
            let on_board = app.page == Page::Soundboard;

            if nav_item(
                ui,
                &p,
                "All Sounds",
                Some(total.to_string()),
                on_board && app.filter == Filter::All,
            ) {
                app.page = Page::Soundboard;
                app.filter = Filter::All;
            }
            if nav_item(
                ui,
                &p,
                "Favorites",
                Some(favorites.to_string()),
                on_board && app.filter == Filter::Favorites,
            ) {
                app.page = Page::Soundboard;
                app.filter = Filter::Favorites;
            }
            if nav_item(
                ui,
                &p,
                "Categories",
                Some(app.config.categories.len().to_string()),
                app.page == Page::Categories,
            ) {
                app.page = Page::Categories;
            }

            ui.add_space(8.0);
            let (line, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().rect_filled(line, CornerRadius::ZERO, p.border);
            ui.add_space(8.0);

            if nav_item(ui, &p, "Settings", None, app.page == Page::Settings) {
                app.page = Page::Settings;
            }
            if nav_item(ui, &p, "About", None, app.page == Page::About) {
                app.page = Page::About;
            }

            // Footer pinned to the bottom
            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                ui.label(
                    RichText::new(format!("RustBoard v{}", env!("CARGO_PKG_VERSION")))
                        .size(11.0)
                        .color(p.muted),
                );
                ui.add_space(2.0);
                let hk_text = if app.config.settings.hotkeys_enabled {
                    format!("Hotkeys: {} registered", app.registered_hotkeys())
                } else {
                    "Hotkeys: disabled".to_string()
                };
                ui.label(RichText::new(hk_text).size(11.0).color(p.muted));
                ui.add_space(2.0);
                ui.label(RichText::new("100% offline").size(11.0).color(p.success));
            });
        });
}

fn nav_item(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    badge: Option<String>,
    active: bool,
) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 34.0), egui::Sense::click());
    let hovered = response.hovered();

    let fill = if active {
        p.accent.gamma_multiply(0.22)
    } else if hovered {
        p.card
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    if active {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0_f32, p.accent.gamma_multiply(0.9)),
            egui::StrokeKind::Inside,
        );
    }
    let text_color = if active || hovered { p.text } else { p.muted };
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.5),
        text_color,
    );
    if let Some(badge) = badge {
        ui.painter().text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            badge,
            egui::FontId::proportional(12.0),
            p.muted,
        );
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}
