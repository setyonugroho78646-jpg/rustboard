//! Edit-sound window: name, file, category, colour, volume, loop, favorite and shortcut.

use crate::app::{ProbeResult, ProbeTarget, RustBoardApp};
use crate::hotkeys::keys;
use crate::models::sound::COLOR_PALETTE;
use crate::models::HotkeyBinding;
use crate::ui::{palette, primary_button, rgb, secondary_button, Palette};
use crate::utils;
use egui::{Align, Align2, Color32, CornerRadius, Layout, Margin, RichText, Stroke, StrokeKind};
use std::time::Duration;

pub fn show(app: &mut RustBoardApp, ctx: &egui::Context) {
    if app.editor.is_none() {
        return;
    }
    let p = palette(app.config.settings.theme);
    let categories = app.config.categories.clone();
    // Other sounds' shortcuts are used for in-app duplicate detection while capturing.
    let other_hotkeys: Vec<(String, String, HotkeyBinding)> = app
        .config
        .sounds
        .iter()
        .filter_map(|s| {
            s.hotkey
                .as_ref()
                .map(|h| (s.id.clone(), s.name.clone(), h.clone()))
        })
        .collect();
    let probe_tx = app.probe_tx.clone();
    let mut do_save = false;
    let mut do_cancel = false;

    if let Some(editor) = app.editor.as_mut() {
        let sound_id = editor.sound_id.clone();

        egui::Window::new("Edit Sound")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                // Shortcut capture: the next key press (with modifiers) becomes the binding.
                if editor.capturing {
                    let events = ui.input(|i| i.events.clone());
                    for event in events {
                        if let egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } = event
                        {
                            if key == egui::Key::Escape {
                                editor.capturing = false;
                                break;
                            }
                            let Some(key_name) = keys::from_egui_key(key) else {
                                continue;
                            };
                            let binding = HotkeyBinding {
                                ctrl: modifiers.ctrl,
                                alt: modifiers.alt,
                                shift: modifiers.shift,
                                super_key: false,
                                key: key_name.to_string(),
                            };
                            editor.capturing = false;
                            match keys::validate_binding(&binding) {
                                Err(message) => editor.error = Some(message),
                                Ok(()) => {
                                    let conflict = other_hotkeys.iter().find(|(id, _, h)| {
                                        id != &sound_id && h == &binding
                                    });
                                    if let Some((_, other_name, _)) = conflict {
                                        editor.error = Some(format!(
                                            "That shortcut is already assigned to '{other_name}'. Choose a different combination."
                                        ));
                                    } else {
                                        editor.hotkey = Some(binding);
                                        editor.error = None;
                                    }
                                }
                            }
                            break;
                        }
                    }
                }

                egui::Grid::new("rb-editor-grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Name").color(p.muted));
                        ui.add(
                            egui::TextEdit::singleline(&mut editor.name)
                                .desired_width(330.0)
                                .margin(Margin::symmetric(8, 6)),
                        );
                        ui.end_row();

                        ui.label(RichText::new("Audio file").color(p.muted));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut editor.path_text)
                                    .desired_width(236.0)
                                    .margin(Margin::symmetric(8, 6)),
                            );
                            if secondary_button(ui, &p, "Browse...") {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("Choose audio file")
                                    .add_filter(
                                        format!("Audio files ({})", utils::SUPPORTED_FORMATS_LABEL),
                                        &utils::SUPPORTED_EXTENSIONS,
                                    )
                                    .pick_file()
                                {
                                    if utils::is_supported_audio(&path) {
                                        editor.path_text = path.display().to_string();
                                        editor.duration_ms = None;
                                        editor.error = None;
                                        let tx = probe_tx.clone();
                                        let probe_path = path.clone();
                                        let _ = std::thread::Builder::new()
                                            .name("rustboard-probe".into())
                                            .spawn(move || {
                                                let duration_ms =
                                                    crate::audio::probe_duration(&probe_path);
                                                let _ = tx.send(ProbeResult {
                                                    target: ProbeTarget::Editor,
                                                    duration_ms,
                                                });
                                            });
                                        ui.ctx()
                                            .request_repaint_after(Duration::from_millis(200));
                                    } else {
                                        editor.error = Some(format!(
                                            "Unsupported format. Supported: {}.",
                                            utils::SUPPORTED_FORMATS_LABEL
                                        ));
                                    }
                                }
                            }
                        });
                        ui.end_row();

                        ui.label(RichText::new("Duration").color(p.muted));
                        let duration_text = match editor.duration_ms {
                            Some(ms) => utils::format_duration(ms),
                            None => "Detecting...".to_string(),
                        };
                        ui.label(RichText::new(duration_text).color(p.text));
                        ui.end_row();

                        ui.label(RichText::new("Category").color(p.muted));
                        let selected_name = categories
                            .iter()
                            .find(|c| c.id == editor.category_id)
                            .map(|c| c.name.clone())
                            .unwrap_or_else(|| "Custom".to_string());
                        egui::ComboBox::from_id_salt("rb-editor-category")
                            .width(220.0)
                            .selected_text(selected_name)
                            .show_ui(ui, |ui| {
                                for category in &categories {
                                    ui.selectable_value(
                                        &mut editor.category_id,
                                        category.id.clone(),
                                        &category.name,
                                    );
                                }
                            });
                        ui.end_row();

                        ui.label(RichText::new("Button colour").color(p.muted));
                        ui.horizontal_wrapped(|ui| {
                            ui.set_max_width(340.0);
                            let mut palette_colors = COLOR_PALETTE.to_vec();
                            if !palette_colors.contains(&editor.color) {
                                palette_colors.insert(0, editor.color);
                            }
                            for color in palette_colors {
                                if swatch(ui, &p, color, editor.color == color) {
                                    editor.color = color;
                                }
                            }
                        });
                        ui.end_row();

                        ui.label(RichText::new("Volume").color(p.muted));
                        ui.horizontal(|ui| {
                            let slider = egui::Slider::new(&mut editor.volume, 0.0..=1.0)
                                .show_value(false)
                                .trailing_fill(true);
                            ui.add_sized([190.0, 20.0], slider);
                            ui.label(
                                RichText::new(format!(
                                    "{}%",
                                    (editor.volume * 100.0).round() as i32
                                ))
                                .color(p.text),
                            );
                        });
                        ui.end_row();

                        ui.label(RichText::new("Options").color(p.muted));
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut editor.looped, "Loop");
                            ui.add_space(8.0);
                            ui.checkbox(&mut editor.favorite, "Favorite");
                        });
                        ui.end_row();

                        ui.label(RichText::new("Shortcut").color(p.muted));
                        ui.vertical(|ui| {
                            ui.set_max_width(340.0);
                            ui.horizontal(|ui| {
                                let label = editor
                                    .hotkey
                                    .as_ref()
                                    .map(|h| h.label())
                                    .unwrap_or_else(|| "None".to_string());
                                ui.label(
                                    RichText::new(label).monospace().size(13.0).color(
                                        if editor.hotkey.is_some() {
                                            p.accent
                                        } else {
                                            p.muted
                                        },
                                    ),
                                );
                                let button_label = if editor.capturing {
                                    "Press keys..."
                                } else if editor.hotkey.is_some() {
                                    "Change"
                                } else {
                                    "Set shortcut"
                                };
                                if secondary_button(ui, &p, button_label) {
                                    editor.capturing = !editor.capturing;
                                    editor.error = None;
                                }
                                if editor.hotkey.is_some()
                                    && secondary_button(ui, &p, "Clear")
                                {
                                    editor.hotkey = None;
                                    editor.capturing = false;
                                    editor.error = None;
                                }
                            });
                            if editor.capturing {
                                ui.label(
                                    RichText::new("Press a key combination now... (Esc to cancel)")
                                        .size(12.0)
                                        .color(p.accent),
                                );
                            } else {
                                ui.label(
                                    RichText::new(
                                        "Works globally, also while RustBoard is minimized. Some combinations may be reserved by Windows or other apps.",
                                    )
                                    .size(11.5)
                                    .color(p.muted),
                                );
                            }
                        });
                        ui.end_row();
                    });

                if let Some(error) = &editor.error {
                    ui.add_space(6.0);
                    egui::Frame::new()
                        .fill(p.danger.gamma_multiply(0.16))
                        .stroke(Stroke::new(1.0_f32, p.danger.gamma_multiply(0.7)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(error.clone()).size(12.5).color(p.text));
                        });
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(4.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, &p, "Save changes") {
                        do_save = true;
                    }
                    if secondary_button(ui, &p, "Cancel") {
                        do_cancel = true;
                    }
                });
            });
    }

    if do_save {
        app.apply_editor();
    } else if do_cancel {
        app.editor = None;
    }
}

fn swatch(ui: &mut egui::Ui, p: &Palette, color: [u8; 3], selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(6), rgb(color));
    if selected {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(7),
            Stroke::new(2.0_f32, Color32::WHITE),
            StrokeKind::Outside,
        );
    } else if response.hovered() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.5_f32, p.text),
            StrokeKind::Inside,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response.clicked()
}
