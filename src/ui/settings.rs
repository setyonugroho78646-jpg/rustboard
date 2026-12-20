//! Settings page and About page.

use crate::app::RustBoardApp;
use crate::audio::{device, Command};
use crate::models::settings::{MAX_MAX_PLAYBACKS, MIN_MAX_PLAYBACKS};
use crate::models::Theme;
use crate::ui::{danger_button, page_header, palette, pill_button, secondary_button, section};
use crate::utils;
use egui::RichText;

fn open_sound_settings() {
    let _ = std::process::Command::new("explorer.exe")
        .arg("ms-settings:sound")
        .spawn();
}

pub fn show(app: &mut RustBoardApp, ui: &mut egui::Ui) {
    let p = palette(app.config.settings.theme);
    page_header(
        ui,
        &p,
        "Settings",
        "Audio, global shortcuts and local data. Everything is stored on this computer only.",
    );
    ui.add_space(12.0);

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            // ---------------- General ----------------
            section(ui, &p, "General", |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Theme").color(p.muted));
                    ui.add_space(8.0);
                    for theme in [Theme::Dark, Theme::Midnight] {
                        let selected = app.config.settings.theme == theme;
                        if pill_button(ui, &p, theme.label(), selected) && !selected {
                            app.set_theme(ui.ctx(), theme);
                        }
                    }
                });
                ui.add_space(4.0);
                if ui
                    .checkbox(
                        &mut app.config.settings.confirm_remove,
                        "Ask for confirmation before removing a sound",
                    )
                    .changed()
                {
                    app.mark_dirty();
                }
                if ui
                    .checkbox(
                        &mut app.config.settings.compact_grid,
                        "Compact sound cards",
                    )
                    .changed()
                {
                    app.mark_dirty();
                }
            });

            // ---------------- Audio ----------------
            section(ui, &p, "Audio", |ui| {
                let mut selection: Option<Option<String>> = None;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Output device").color(p.muted));
                    let current_label = match &app.config.settings.output_device {
                        None => "System default".to_string(),
                        Some(name) => name.clone(),
                    };
                    let current_is_default = app.config.settings.output_device.is_none();
                    let configured = app.config.settings.output_device.clone();
                    let outputs = app.outputs.clone();
                    egui::ComboBox::from_id_salt("rb-settings-device")
                        .width(320.0)
                        .selected_text(current_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(current_is_default, "System default")
                                .clicked()
                            {
                                selection = Some(None);
                            }
                            for device in &outputs {
                                let selected = configured.as_deref() == Some(device.as_str());
                                if ui.selectable_label(selected, device).clicked() {
                                    selection = Some(Some(device.clone()));
                                }
                            }
                        });
                    if secondary_button(ui, &p, "Refresh") {
                        app.engine.send(Command::EnumerateDevices);
                    }
                });
                if let Some(choice) = selection {
                    app.select_device(choice);
                }

                let active = app
                    .device_current
                    .clone()
                    .unwrap_or_else(|| "No output device".to_string());
                ui.label(
                    RichText::new(format!("Active output: {active}"))
                        .size(12.5)
                        .color(p.muted),
                );
                if app.outputs.is_empty() {
                    ui.label(
                        RichText::new("No output devices are currently reported by Windows.")
                            .size(12.5)
                            .color(p.warning),
                    );
                }
                if let Some(note) = &app.device_note {
                    ui.label(RichText::new(note.clone()).size(12.5).color(p.warning));
                }

                ui.add_space(8.0);
                let mut input_selection: Option<Option<String>> = None;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Microphone input").color(p.muted));
                    let configured_in = app.config.settings.input_device.clone();
                    let inputs = app.inputs.clone();
                    egui::ComboBox::from_id_salt("rb-settings-input")
                        .width(320.0)
                        .selected_text(
                            configured_in
                                .clone()
                                .unwrap_or_else(|| "Off (no microphone)".to_string()),
                        )
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(configured_in.is_none(), "Off (no microphone)")
                                .clicked()
                            {
                                input_selection = Some(None);
                            }
                            for device in &inputs {
                                let selected = configured_in.as_deref() == Some(device.as_str());
                                if ui.selectable_label(selected, device).clicked() {
                                    input_selection = Some(Some(device.clone()));
                                }
                            }
                        });
                });
                if let Some(choice) = input_selection {
                    app.select_input_device(choice);
                }

                // Monitoring is strictly manual: choosing a microphone above never captures or
                // plays it back until this box is ticked.
                let has_mic = app.config.settings.input_device.is_some();
                let mut passthrough = app.config.settings.mic_passthrough;
                if ui
                    .add_enabled(
                        has_mic,
                        egui::Checkbox::new(
                            &mut passthrough,
                            "Monitor microphone (mix it into the Output device)",
                        ),
                    )
                    .changed()
                {
                    app.set_mic_passthrough(passthrough);
                }
                ui.label(
                    RichText::new(
                        "Manual and off by default. Leave it off for normal soundboard use; turn it on only to hear your microphone or to mix it into the virtual microphone other apps use.",
                    )
                    .size(12.0)
                    .color(p.muted),
                );

                match (&app.input_current, &app.input_note) {
                    (Some(name), _) => {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Active monitoring: {name}"))
                                    .size(12.5)
                                    .color(p.success),
                            );
                            ui.add_space(8.0);
                            ui.label(RichText::new("Mic level").size(12.0).color(p.muted));
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(140.0, 10.0),
                                egui::Sense::hover(),
                            );
                            let painter = ui.painter();
                            painter.rect_filled(rect, egui::CornerRadius::same(5), p.border);
                            let level = app.input_level.clamp(0.0, 1.0);
                            if level > 0.001 {
                                let mut fill = rect;
                                fill.set_width((rect.width() * level).max(4.0));
                                let color = if level > 0.95 {
                                    p.danger
                                } else if level > 0.75 {
                                    p.warning
                                } else {
                                    p.success
                                };
                                painter.rect_filled(fill, egui::CornerRadius::same(5), color);
                            }
                        });
                    }
                    (None, Some(note)) => {
                        ui.label(RichText::new(note.clone()).size(12.5).color(p.warning));
                    }
                    (None, None) => {
                        ui.label(
                            RichText::new("Microphone monitoring: off")
                                .size(12.5)
                                .color(p.muted),
                        );
                    }
                }
                if app.inputs.is_empty() {
                    ui.label(
                        RichText::new("No microphone or recording devices are currently reported by Windows.")
                            .size(12.5)
                            .color(p.warning),
                    );
                }

                // ---- Use as a microphone in any app (Discord, Roblox, OBS, Zoom, games, ...) ----
                ui.add_space(10.0);
                ui.label(
                    RichText::new("Use as a microphone in any app")
                        .strong()
                        .color(p.text),
                );
                let monitoring = app.config.settings.mic_passthrough;
                let active_output = app.device_current.clone();
                let virtual_outputs: Vec<String> = app
                    .outputs
                    .iter()
                    .filter(|name| device::is_virtual_output(name))
                    .cloned()
                    .collect();
                match active_output.clone() {
                    Some(active) if device::is_virtual_output(&active) => {
                        if let Some(mic) = device::virtual_mic_for(&active, &app.inputs) {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Ready. In any app choose \"{mic}\" as the microphone."
                                    ))
                                    .size(12.5)
                                    .color(p.success),
                                );
                                if secondary_button(ui, &p, "Copy name") {
                                    ui.ctx().copy_text(mic.clone());
                                }
                            });
                            let lower = active.to_ascii_lowercase();
                            let own_driver = lower.contains("rustboard");
                            let voicemeeter = lower.contains("voicemeeter");
                            let monitoring_text = if monitoring {
                                "Microphone monitoring is on: your microphone + the soundboard are sent."
                            } else {
                                "Microphone monitoring is off, so only the soundboard is sent. Tick 'Monitor microphone' above to send your microphone too."
                            };
                            let monitoring_text = if voicemeeter {
                                format!(
                                    "{monitoring_text} In Voicemeeter keep B1 enabled on the input strip you send to."
                                )
                            } else {
                                monitoring_text.to_string()
                            };
                            ui.label(RichText::new(monitoring_text).size(12.0).color(p.muted));
                            ui.label(
                                RichText::new(if own_driver {
                                    "Works in Discord, Roblox, OBS, Zoom, Google Meet, Steam, games, browsers and any other app that lists recording devices. Apps that only use the Windows default microphone: set \"RustBoard Input Device\" as Default Device and Default Communication Device in Windows Sound settings > Input."
                                } else {
                                    "Works in any app that lists recording devices. Apps that only use the Windows default microphone (Roblox, many games, browsers): set that recording device as Default Device and Default Communication Device under Windows Sound settings > Input. Tip: rename it to \"RustBoard\" so other apps list it as RustBoard."
                                })
                                .size(12.0)
                                .color(p.muted),
                            );
                            if own_driver
                                && secondary_button(ui, &p, "Open Windows Sound settings")
                            {
                                open_sound_settings();
                            }
                        } else {
                            ui.label(
                                RichText::new(
                                    "Virtual output in use, but its recording endpoint (RustBoard Input Device / Voicemeeter Out B1 / CABLE Output) is not enabled in Windows, so other apps cannot pick it up yet. Enable it under Windows Sound settings > Recording.",
                                )
                                .size(12.0)
                                .color(p.warning),
                            );
                        }
                    }
                    _ => {
                        if virtual_outputs.is_empty() {
                            ui.label(
                                RichText::new(
                                    "No virtual microphone device found. Install the RustBoard Virtual Audio driver (or Voicemeeter / VB-CABLE), click Refresh above, then Set up. RustBoard will send the soundboard into it so any app (Discord, Roblox, OBS, Zoom, games...) can pick it as a microphone.",
                                )
                                .size(12.0)
                                .color(p.warning),
                            );
                        } else {
                            let preferred = device::preferred_virtual_output(&app.outputs)
                                .unwrap_or_else(|| virtual_outputs[0].clone());
                            ui.label(
                                RichText::new(format!(
                                    "Other apps cannot pick RustBoard directly; it needs a virtual audio device to act as the microphone. Set up routes the soundboard into \"{preferred}\" automatically, the device other apps can use as their microphone."
                                ))
                                .size(12.0)
                                .color(p.muted),
                            );
                            ui.add_space(2.0);
                            if pill_button(ui, &p, "Set up virtual microphone", true) {
                                app.setup_virtual_output();
                            }
                        }
                        if monitoring {
                            if let Some(physical) = active_output
                                .as_deref()
                                .filter(|name| !device::is_virtual_output(name))
                            {
                                ui.label(
                                    RichText::new(format!(
                                        "Monitoring is on while Output is \"{physical}\": your microphone is playing through this speaker/headphone and can cause feedback."
                                    ))
                                    .size(12.0)
                                    .color(p.warning),
                                );
                            }
                        }
                    }
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Master volume").color(p.muted));
                    let mut volume = app.config.settings.master_volume;
                    let slider = egui::Slider::new(&mut volume, 0.0..=1.0)
                        .show_value(false)
                        .trailing_fill(true);
                    if ui.add_sized([200.0, 20.0], slider).changed() {
                        app.set_master_volume(volume);
                    }
                    ui.label(
                        RichText::new(format!("{}%", (volume * 100.0).round() as i32))
                            .color(p.text),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Maximum simultaneous playbacks").color(p.muted));
                    let mut limit = app.config.settings.max_playbacks;
                    if ui
                        .add(
                            egui::DragValue::new(&mut limit)
                                .range(MIN_MAX_PLAYBACKS..=MAX_MAX_PLAYBACKS),
                        )
                        .changed()
                    {
                        app.set_max_playbacks(limit);
                    }
                    ui.label(
                        RichText::new(format!(
                            "({} active now)",
                            app.active.len()
                        ))
                        .size(12.0)
                        .color(p.muted),
                    );
                });
                ui.label(
                    RichText::new(
                        "When the limit is reached, new playbacks are refused with a notice. Looping sounds keep their slot until stopped.",
                    )
                    .size(12.0)
                    .color(p.muted),
                );
            });

            // ---------------- Hotkeys ----------------
            section(ui, &p, "Hotkeys", |ui| {
                if ui
                    .checkbox(
                        &mut app.config.settings.hotkeys_enabled,
                        "Enable global hotkeys",
                    )
                    .changed()
                {
                    let enabled = app.config.settings.hotkeys_enabled;
                    app.set_hotkeys_enabled(enabled);
                }
                if let Some(error) = app.hotkey_backend_error() {
                    ui.label(RichText::new(error.to_string()).color(p.danger).size(12.5));
                }
                ui.label(
                    RichText::new(format!(
                        "{} shortcut(s) registered. Shortcuts work while RustBoard is minimized or in the background. Some combinations may be reserved by Windows or other applications and can be consumed while registered.",
                        app.registered_hotkeys()
                    ))
                    .size(12.0)
                    .color(p.muted),
                );
                ui.add_space(6.0);

                let assigned: Vec<(String, String, Option<String>)> = app
                    .config
                    .sounds
                    .iter()
                    .filter_map(|s| {
                        s.hotkey.as_ref().map(|h| {
                            (
                                s.id.clone(),
                                s.name.clone(),
                                Some(h.label()),
                            )
                        })
                    })
                    .collect();

                if assigned.is_empty() {
                    ui.label(
                        RichText::new(
                            "No shortcuts assigned yet. Right click a sound, choose Edit..., then Set shortcut.",
                        )
                        .size(12.5)
                        .color(p.muted),
                    );
                } else {
                    for (sound_id, name, label) in &assigned {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(name).strong().color(p.text));
                            ui.label(
                                RichText::new(label.clone().unwrap_or_default())
                                    .monospace()
                                    .color(p.accent),
                            );
                            if let Some(failure) = app.hotkey_failures().get(sound_id) {
                                ui.label(
                                    RichText::new(failure.clone()).size(12.0).color(p.danger),
                                );
                            } else if app.config.settings.hotkeys_enabled {
                                ui.label(RichText::new("Registered").size(12.0).color(p.success));
                            } else {
                                ui.label(RichText::new("Disabled").size(12.0).color(p.muted));
                            }
                        });
                    }
                }
            });

            // ---------------- Storage ----------------
            section(ui, &p, "Storage", |ui| {
                ui.label(RichText::new("Configuration file").color(p.muted).size(12.5));
                ui.label(
                    RichText::new(app.config_path.display().to_string())
                        .monospace()
                        .size(12.0)
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if secondary_button(ui, &p, "Open folder") {
                        app.open_config_folder();
                    }
                    if app.persistence_blocked.is_none()
                        && secondary_button(ui, &p, "Save now")
                    {
                        app.save_now();
                        if app.persistence_blocked.is_none() {
                            app.toast_success("Configuration saved.");
                        }
                    }
                });
                if let Some(reason) = &app.persistence_blocked {
                    ui.label(RichText::new(reason.clone()).size(12.0).color(p.danger));
                }
                ui.add_space(8.0);
                ui.label(
                    RichText::new(
                        "Reset settings restores theme, audio, hotkey and grid defaults. Sounds, categories and audio files are kept.",
                    )
                    .size(12.0)
                    .color(p.muted),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if app.confirm_reset {
                        if danger_button(ui, &p, "Yes, reset settings") {
                            app.reset_settings(ui.ctx());
                        }
                        if secondary_button(ui, &p, "Cancel") {
                            app.confirm_reset = false;
                        }
                    } else if secondary_button(ui, &p, "Reset settings...") {
                        app.confirm_reset = true;
                    }
                });
            });
        });
}

pub fn show_about(app: &mut RustBoardApp, ui: &mut egui::Ui) {
    let p = palette(app.config.settings.theme);
    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            page_header(ui, &p, "About RustBoard", "");
            ui.add_space(12.0);

            section(ui, &p, "RustBoard", |ui| {
                ui.label(
                    RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                        .strong()
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "A lightweight, native Windows soundboard built with Rust, egui/eframe and rodio. Everything runs locally on this computer: no accounts, no servers, no telemetry, no update checks and no network requests at runtime.",
                    )
                    .size(13.0)
                    .color(p.muted),
                );
            });

            section(ui, &p, "Audio formats", |ui| {
                ui.label(
                    RichText::new(format!(
                        "Import: {} (decoded with rodio using symphonia, hound, lewton and claxon).",
                        utils::SUPPORTED_FORMATS_LABEL
                    ))
                    .size(13.0)
                    .color(p.muted),
                );
                ui.label(
                    RichText::new(
                        "Each playback streams from the original file. Files are never copied, modified or uploaded.",
                    )
                    .size(13.0)
                    .color(p.muted),
                );
            });

            section(ui, &p, "Using the soundboard", |ui| {
                for line in [
                    "Left click a card to play it. Click again to layer another playback of the same sound.",
                    "Right click a card to play, stop, edit, favorite, loop, reorder or remove it.",
                    "Drag a card onto another card to reorder the grid.",
                    "The shortcut pill on a card shows its global hotkey; assign one in Edit...",
                    "Stop All on the bottom bar silences every active playback.",
                ] {
                    ui.label(RichText::new(format!("• {line}")).size(13.0).color(p.muted));
                }
            });

            section(ui, &p, "Local data", |ui| {
                ui.label(
                    RichText::new(format!("Configuration: {}", app.config_path.display()))
                        .monospace()
                        .size(12.0)
                        .color(p.muted),
                );
                ui.label(
                    RichText::new(
                        "Removing a sound only removes its entry from RustBoard. Audio files on disk are never deleted by the app.",
                    )
                    .size(13.0)
                    .color(p.muted),
                );
            });
        });
}
