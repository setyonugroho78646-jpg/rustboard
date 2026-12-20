//! Bottom playback control bar: master volume, Stop All, pause and active playback info.

use crate::app::RustBoardApp;
use crate::ui::palette;
use egui::{Align, Color32, CornerRadius, Layout, Margin, RichText};

pub fn show(app: &mut RustBoardApp, ctx: &egui::Context) {
    let p = palette(app.config.settings.theme);
    let active_count = app.active.len();
    let limit = app.config.settings.max_playbacks;

    egui::TopBottomPanel::bottom("controls")
        .exact_height(66.0)
        .frame(
            egui::Frame::new()
                .fill(p.panel)
                .inner_margin(Margin::symmetric(16, 10)),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label(RichText::new("Master").size(12.5).color(p.muted));
                let mut volume = app.config.settings.master_volume;
                let slider = egui::Slider::new(&mut volume, 0.0..=1.0)
                    .show_value(false)
                    .trailing_fill(true);
                if ui.add_sized([150.0, 20.0], slider).changed() {
                    app.set_master_volume(volume);
                }
                ui.add_sized(
                    [40.0, 20.0],
                    egui::Label::new(
                        RichText::new(format!("{}%", (volume * 100.0).round() as i32))
                            .color(p.text)
                            .size(12.5),
                    ),
                );

                ui.add_space(10.0);

                let can_stop = active_count > 0;
                let stop_text = RichText::new("Stop All")
                    .color(if can_stop { Color32::WHITE } else { p.muted })
                    .strong()
                    .size(13.0);
                let stop_button = egui::Button::new(stop_text)
                    .fill(if can_stop { p.danger } else { p.card })
                    .stroke(if can_stop {
                        egui::Stroke::NONE
                    } else {
                        egui::Stroke::new(1.0_f32, p.border)
                    })
                    .corner_radius(8)
                    .min_size(egui::vec2(92.0, 32.0));
                if ui.add_enabled(can_stop, stop_button).clicked() {
                    app.stop_all();
                }

                let pause_label = if app.paused { "Resume" } else { "Pause" };
                let pause_button = egui::Button::new(
                    RichText::new(pause_label)
                        .color(if can_stop { p.text } else { p.muted })
                        .size(13.0),
                )
                .fill(p.card)
                .stroke(egui::Stroke::new(1.0_f32, p.border))
                .corner_radius(8)
                .min_size(egui::vec2(84.0, 32.0));
                if ui.add_enabled(can_stop, pause_button).clicked() {
                    app.toggle_pause();
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if active_count == 0 {
                        ui.label(RichText::new("Idle").size(12.5).color(p.muted));
                    } else {
                        let summary = app.active_summary();
                        ui.label(
                            RichText::new(format!("{summary}  •  {active_count} / {limit} active"))
                                .size(12.5)
                                .color(p.text),
                        );
                        let (dot_rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        ui.painter().circle_filled(
                            dot_rect.center(),
                            5.0,
                            if app.paused { p.warning } else { p.success },
                        );
                        let _ = CornerRadius::ZERO;
                    }
                });
            });
        });
}
