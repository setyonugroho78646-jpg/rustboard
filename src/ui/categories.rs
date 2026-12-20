//! Categories management page: rename, add and delete categories.

use crate::app::RustBoardApp;
use crate::models::FALLBACK_CATEGORY_ID;
use crate::ui::{page_header, palette, primary_button, secondary_button};
use egui::{Align, CornerRadius, Layout, Margin, RichText, Stroke};

pub fn show(app: &mut RustBoardApp, ui: &mut egui::Ui) {
    let p = palette(app.config.settings.theme);
    page_header(
        ui,
        &p,
        "Categories",
        "Organize sounds into categories. Renaming updates every sound in that category.",
    );
    ui.add_space(12.0);

    // Add a new category
    ui.horizontal(|ui| {
        egui::Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(8)
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut app.new_category_name)
                        .hint_text("New category name")
                        .desired_width(240.0)
                        .frame(false),
                );
                let submit_with_enter =
                    response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if submit_with_enter {
                    app.add_category();
                }
            });
        if primary_button(ui, &p, "Add Category") {
            app.add_category();
        }
    });
    ui.add_space(12.0);

    let counts: Vec<usize> = app
        .config
        .categories
        .iter()
        .map(|c| {
            app.config
                .sounds
                .iter()
                .filter(|s| s.category_id == c.id)
                .count()
        })
        .collect();

    let mut delete_request: Option<String> = None;
    let mut changed = false;

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            for (i, category) in app.config.categories.iter_mut().enumerate() {
                egui::Frame::new()
                    .fill(p.card)
                    .stroke(Stroke::new(1.0_f32, p.border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let response = ui.add(
                                egui::TextEdit::singleline(&mut category.name)
                                    .desired_width(240.0)
                                    .margin(Margin::symmetric(8, 6)),
                            );
                            if response.changed() {
                                changed = true;
                            }
                            if response.lost_focus() {
                                let trimmed = category.name.trim().to_string();
                                if trimmed.is_empty() {
                                    category.name = "Category".to_string();
                                } else if trimmed != category.name {
                                    category.name = trimmed;
                                }
                                changed = true;
                            }
                            let count = counts.get(i).copied().unwrap_or(0);
                            ui.label(
                                RichText::new(format!(
                                    "{count} sound{}",
                                    if count == 1 { "" } else { "s" }
                                ))
                                .size(12.5)
                                .color(p.muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let can_delete = category.id != FALLBACK_CATEGORY_ID;
                                let button = egui::Button::new(
                                    RichText::new("Delete").color(if can_delete {
                                        p.danger
                                    } else {
                                        p.muted
                                    }),
                                )
                                .fill(p.card_hover)
                                .stroke(Stroke::new(1.0_f32, p.border))
                                .corner_radius(7);
                                let clicked = ui
                                    .add_enabled(can_delete, button)
                                    .on_hover_text(if can_delete {
                                        "Delete this category. Its sounds are moved to Custom."
                                    } else {
                                        "The Custom category is the fallback and cannot be deleted."
                                    })
                                    .clicked();
                                if clicked {
                                    delete_request = Some(category.id.clone());
                                }
                            });
                        });
                        if category.id == FALLBACK_CATEGORY_ID {
                            ui.label(
                                RichText::new(
                                    "Fallback category: sounds from deleted categories are moved here.",
                                )
                                .size(11.5)
                                .color(p.muted),
                            );
                        }
                    });
                ui.add_space(8.0);
            }
            ui.add_space(6.0);
            if secondary_button(ui, &p, "Back to soundboard") {
                app.page = crate::ui::Page::Soundboard;
            }
        });

    if changed {
        app.mark_dirty();
    }
    if let Some(id) = delete_request {
        app.delete_category(&id);
    }
}
