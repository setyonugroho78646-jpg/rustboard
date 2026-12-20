//! Soundboard page: header, search, category chips and the responsive card grid.

use crate::app::RustBoardApp;
use crate::models::Sound;
use crate::ui::{
    mix, palette, pill_button, primary_button, rgb, secondary_button, Filter, Palette,
};
use crate::utils;
use egui::{
    pos2, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText, Sense,
    Stroke, StrokeKind,
};

pub fn show(app: &mut RustBoardApp, ui: &mut egui::Ui) {
    let p = palette(app.config.settings.theme);
    let indices = app.filtered_indices();
    let compact = app.config.settings.compact_grid;
    let search_active = !app.search.trim().is_empty();

    // Header row
    ui.horizontal(|ui| {
        let title = app.filter_title();
        ui.label(RichText::new(title).size(24.0).strong().color(p.text));
        ui.label(
            RichText::new(format!(
                "{} of {} shown",
                indices.len(),
                app.config.sounds.len()
            ))
            .size(12.5)
            .color(p.muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if primary_button(ui, &p, "+ Add Sound") {
                app.add_sounds_dialog();
            }
            let toggle_label = if compact {
                "Comfortable grid"
            } else {
                "Compact grid"
            };
            if secondary_button(ui, &p, toggle_label) {
                app.toggle_grid_density();
            }
        });
    });
    ui.add_space(4.0);

    // Search row
    ui.horizontal(|ui| {
        egui::Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(8)
            .inner_margin(Margin::symmetric(8, 3))
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.search)
                        .hint_text("Search sounds...")
                        .desired_width(260.0)
                        .frame(false),
                );
            });
        if search_active && secondary_button(ui, &p, "Clear search") {
            app.search.clear();
        }
    });
    ui.add_space(2.0);

    // Filter chips
    ui.horizontal_wrapped(|ui| {
        if pill_button(ui, &p, "All", app.filter == Filter::All) {
            app.filter = Filter::All;
        }
        if pill_button(ui, &p, "Favorites", app.filter == Filter::Favorites) {
            app.filter = Filter::Favorites;
        }
        let categories = app.config.categories.clone();
        for category in &categories {
            let selected = app.filter == Filter::Category(category.id.clone());
            if pill_button(ui, &p, &category.name, selected) {
                app.filter = Filter::Category(category.id.clone());
            }
        }
    });
    ui.add_space(8.0);

    // Empty states
    if app.config.sounds.is_empty() {
        ui.add_space(44.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("No sounds yet").size(20.0).strong().color(p.text));
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "Add local audio files ({}) to build your soundboard.\nFiles stay where they are on your computer; RustBoard only stores their location.",
                    utils::SUPPORTED_FORMATS_LABEL
                ))
                .size(13.0)
                .color(p.muted),
            );
            ui.add_space(12.0);
            if primary_button(ui, &p, "+ Add Sound") {
                app.add_sounds_dialog();
            }
        });
        return;
    }
    if indices.is_empty() {
        ui.add_space(44.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("No sounds match").size(18.0).strong().color(p.text));
            ui.add_space(4.0);
            let message = if search_active {
                "Try a different search term, or clear the search."
            } else if app.filter == Filter::Favorites {
                "No favorites yet. Right click a sound and choose 'Add to favorites'."
            } else {
                "This category is empty. Add sounds while this filter is active, or move sounds here from Edit."
            };
            ui.label(RichText::new(message).size(13.0).color(p.muted));
            if search_active {
                ui.add_space(8.0);
                if secondary_button(ui, &p, "Clear search") {
                    app.search.clear();
                }
            }
        });
        return;
    }

    // Recompute the drop target every frame so a stale target is never used on release.
    if app.drag.is_some() {
        app.drop_target = None;
    }

    let card_w = if compact { 138.0 } else { 178.0 };
    let card_h = if compact { 64.0 } else { 96.0 };

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
            ui.horizontal_wrapped(|ui| {
                for idx in indices {
                    if let Some(sound) = app.config.sounds.get(idx).cloned() {
                        draw_card(ui, app, idx, &sound, card_w, card_h, compact, &p);
                    }
                }
            });
            ui.add_space(10.0);
        });

    // Safety net: if the button was released without a drag_stopped event, clear drag state.
    if app.drag.is_some() && ui.input(|i| !i.pointer.any_down()) {
        app.drag = None;
        app.drop_target = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    ui: &mut egui::Ui,
    app: &mut RustBoardApp,
    idx: usize,
    sound: &Sound,
    card_w: f32,
    card_h: f32,
    compact: bool,
    p: &Palette,
) {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(card_w, card_h), Sense::click_and_drag());

    let playing = app.active.values().any(|id| id == &sound.id);
    let missing = app.missing_files.contains(&sound.id);
    let mut dragging_me = app
        .drag
        .as_ref()
        .map(|(id, _)| id == &sound.id)
        .unwrap_or(false);
    let drop_here = app.drop_target == Some(idx) && !dragging_me;
    let hovered = response.hovered();

    let accent = rgb(sound.color);
    let radius = CornerRadius::same(12);
    let base = if hovered || drop_here {
        p.card_hover
    } else {
        p.card
    };
    let tint = if playing {
        0.26
    } else if drop_here {
        0.24
    } else if hovered {
        0.15
    } else {
        0.09
    };
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, radius, mix(base, accent, tint));
    let stroke = if playing {
        Stroke::new(2.0_f32, accent)
    } else if drop_here || dragging_me {
        Stroke::new(2.0_f32, p.accent)
    } else if hovered {
        Stroke::new(1.5_f32, mix(p.border, accent, 0.7))
    } else {
        Stroke::new(1.0_f32, p.border)
    };
    painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);

    // Colour bar on the left identifies the sound colour at a glance.
    painter.rect_filled(
        Rect::from_min_max(
            pos2(rect.left() + 10.0, rect.top() + 12.0),
            pos2(rect.left() + 14.0, rect.bottom() - 12.0),
        ),
        CornerRadius::same(2),
        accent,
    );

    // Name, wrapped and clipped to two lines.
    let name_pos = pos2(rect.left() + 22.0, rect.top() + 9.0);
    let wrap_w = card_w - 50.0;
    let galley = painter.layout(
        sound.name.clone(),
        FontId::proportional(if compact { 13.5 } else { 15.0 }),
        Color32::PLACEHOLDER,
        wrap_w,
    );
    let name_clip = Rect::from_min_size(
        name_pos,
        egui::vec2(card_w - 30.0, if compact { 32.0 } else { 42.0 }),
    );
    painter
        .with_clip_rect(name_clip.intersect(painter.clip_rect()))
        .galley(name_pos, galley, Color32::WHITE);

    // Status icons (top-right): favorite star, missing-file marker, animated playing bars.
    let mut icon_right = rect.right() - 12.0;
    if sound.favorite {
        painter.text(
            pos2(icon_right, rect.top() + 16.0),
            Align2::RIGHT_CENTER,
            "★",
            FontId::proportional(14.0),
            Color32::from_rgb(0xff, 0xc8, 0x3c),
        );
        icon_right -= 18.0;
    }
    if missing {
        painter.text(
            pos2(icon_right, rect.top() + 16.0),
            Align2::RIGHT_CENTER,
            "!",
            FontId::proportional(15.0),
            p.danger,
        );
        icon_right -= 16.0;
    }
    if playing {
        let t = ui.input(|i| i.time) as f32;
        for (k, phase) in [0.0f32, 1.3, 2.6].into_iter().enumerate() {
            let h = 4.0 + 8.0 * (0.5 + 0.5 * (t * 5.0 + phase).sin());
            let x = icon_right - 16.0 + k as f32 * 5.5;
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(x, rect.top() + 19.0 - h),
                    pos2(x + 3.0, rect.top() + 19.0),
                ),
                CornerRadius::same(1),
                accent,
            );
        }
    }

    // Bottom row: shortcut pill (or category name) and duration.
    let bottom_y = rect.bottom() - 16.0;
    if let Some(hotkey) = &sound.hotkey {
        let text_color = mix(accent, Color32::WHITE, 0.5);
        let galley = painter.layout_no_wrap(
            hotkey.label(),
            FontId::monospace(if compact { 9.5 } else { 10.5 }),
            text_color,
        );
        let pill = Rect::from_min_size(
            pos2(rect.left() + 12.0, bottom_y - galley.size().y * 0.5 - 3.0),
            galley.size() + egui::vec2(12.0, 6.0),
        );
        let clip = Rect::from_min_max(
            pos2(rect.left() + 8.0, rect.top()),
            pos2(rect.right() - 42.0, rect.bottom()),
        )
        .intersect(painter.clip_rect());
        let bottom_painter = painter.with_clip_rect(clip);
        bottom_painter.rect_filled(pill, CornerRadius::same(5), accent.gamma_multiply(0.24));
        bottom_painter.galley(
            pos2(pill.left() + 6.0, pill.top() + 3.0),
            galley,
            text_color,
        );
    } else {
        painter.text(
            pos2(rect.left() + 14.0, bottom_y),
            Align2::LEFT_CENTER,
            app.category_name(&sound.category_id),
            FontId::proportional(11.0),
            p.muted,
        );
    }
    if let Some(ms) = sound.duration_ms {
        painter.text(
            pos2(rect.right() - 12.0, bottom_y),
            Align2::RIGHT_CENTER,
            utils::format_duration(ms),
            FontId::proportional(11.0),
            p.muted,
        );
    }

    // Tooltip
    let mut tip = format!(
        "{}\n{}\nLeft click: play  •  Right click: edit / remove  •  Drag: reorder",
        sound.name,
        sound.path.display()
    );
    if missing {
        tip.push_str("\nFile not found. Use Edit to point to the file's new location.");
    }
    let response = response.on_hover_text(tip).on_hover_cursor(if dragging_me {
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::PointingHand
    });

    // Drag to reorder
    if response.drag_started() {
        app.drag = Some((sound.id.clone(), idx));
        app.drop_target = None;
        dragging_me = true;
    }
    if app.drag.is_some() {
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
            if rect.contains(pos) {
                if dragging_me {
                    app.drop_target = None;
                } else {
                    app.drop_target = Some(idx);
                }
            }
        }
    }
    if response.drag_stopped() {
        if let Some((_, from)) = app.drag.take() {
            if let Some(to) = app.drop_target.take() {
                app.reorder_sound(from, to);
            }
        }
    }

    if response.clicked() {
        app.play_sound(&sound.id);
    }

    response.context_menu(|ui| {
        ui.set_min_width(200.0);
        if ui.button("Play").clicked() {
            app.play_sound(&sound.id);
            ui.close_menu();
        }
        if ui.button("Stop this sound").clicked() {
            app.stop_sound(&sound.id);
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Edit...").clicked() {
            app.open_editor(&sound.id);
            ui.close_menu();
        }
        if ui
            .button(if sound.favorite {
                "Remove from favorites"
            } else {
                "Add to favorites"
            })
            .clicked()
        {
            app.toggle_favorite(idx);
            ui.close_menu();
        }
        if ui
            .button(if sound.looped {
                "Disable loop"
            } else {
                "Enable loop"
            })
            .clicked()
        {
            app.toggle_loop(idx);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .add_enabled(idx > 0, egui::Button::new("Move earlier"))
            .clicked()
        {
            app.reorder_sound(idx, idx.saturating_sub(1));
            ui.close_menu();
        }
        if ui
            .add_enabled(
                idx + 1 < app.config.sounds.len(),
                egui::Button::new("Move later"),
            )
            .clicked()
        {
            app.reorder_sound(idx, idx + 1);
            ui.close_menu();
        }
        ui.separator();
        if ui
            .button(RichText::new("Remove...").color(p.danger))
            .clicked()
        {
            app.request_remove(&sound.id);
            ui.close_menu();
        }
    });
}
