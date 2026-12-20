use eframe::egui;

use crate::config::CameraDriver;
use super::V380App;

impl V380App {
    pub fn show_controls_ui(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
                ui.add_space(10.0);
                ui.separator();

                if self.config.driver == CameraDriver::RtspOnly {
                    ui.label("Kontrol PTZ, Preset, dan Pengaturan Gambar hanya tersedia untuk driver ONVIF Generic atau V380 Legacy.");
                } else {
                    let ptz_enabled = !self.connected || self.capabilities.has_ptz;
                    let preset_enabled = !self.connected || self.capabilities.has_presets;
                    let imaging_enabled = !self.connected || self.capabilities.has_imaging;

                    ui.columns(2, |cols| {
                        cols[0].heading("Kontrol Motor PTZ & Preset");
                        cols[0].add_space(4.0);
                        if !ptz_enabled {
                            cols[0].label(
                                egui::RichText::new("Kamera tidak melaporkan layanan PTZ.")
                                    .small()
                                    .weak(),
                            );
                        } else if !preset_enabled {
                            cols[0].label(
                                egui::RichText::new("Layanan preset tidak tersedia.")
                                    .small()
                                    .weak(),
                            );
                        }

                        cols[0].add_enabled_ui(ptz_enabled, |ui| {
                            egui::Grid::new("ptz_dpad")
                                .spacing([6.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("");
                                    if ui
                                        .add_sized([76.0, 32.0], egui::Button::new("Atas"))
                                        .clicked()
                                    {
                                        self.trigger_ptz_step(ctx, 0.0, self.ptz_speed, "Atas");
                                    }
                                    ui.label("");
                                    ui.end_row();

                                    if ui
                                        .add_sized([76.0, 32.0], egui::Button::new("Kiri"))
                                        .clicked()
                                    {
                                        self.trigger_ptz_step(ctx, -self.ptz_speed, 0.0, "Kiri");
                                    }
                                    if ui
                                        .add_sized([76.0, 32.0], egui::Button::new("Home"))
                                        .clicked()
                                    {
                                        self.trigger_ptz_command(ctx, "home");
                                    }
                                    if ui
                                        .add_sized([76.0, 32.0], egui::Button::new("Kanan"))
                                        .clicked()
                                    {
                                        self.trigger_ptz_step(ctx, self.ptz_speed, 0.0, "Kanan");
                                    }
                                    ui.end_row();

                                    ui.label("");
                                    if ui
                                        .add_sized([76.0, 32.0], egui::Button::new("Bawah"))
                                        .clicked()
                                    {
                                        self.trigger_ptz_step(ctx, 0.0, -self.ptz_speed, "Bawah");
                                    }
                                    if ui
                                        .add_sized([76.0, 32.0], egui::Button::new("STOP"))
                                        .clicked()
                                    {
                                        self.trigger_ptz_command(ctx, "stop");
                                    }
                                    ui.end_row();
                                });

                            ui.add_space(6.0);
                            ui.add(
                                egui::Slider::new(&mut self.ptz_speed, 0.1..=1.0)
                                    .text("Kecepatan Motor"),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.ptz_step_ms, 200..=1500)
                                    .text("Durasi Gerak (ms)"),
                            );

                            ui.add_space(6.0);
                            ui.add_enabled_ui(preset_enabled, |ui| {
                                ui.strong("Posisi Preset Tersimpan:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.new_preset_name)
                                            .hint_text("Nama posisi baru")
                                            .desired_width(140.0),
                                    );
                                    if ui.button("Simpan Posisi").clicked() {
                                        self.trigger_preset_set(ctx);
                                    }
                                });

                                let preset_snapshot = self.presets.clone();
                                for (tok, name) in preset_snapshot {
                                    ui.horizontal(|ui| {
                                        ui.label(format!("[{}] {}", tok, name));
                                        if ui.small_button("Arahkan").clicked() {
                                            self.trigger_preset_goto(ctx, tok);
                                        }
                                    });
                                }
                            });
                        });

                        cols[1].heading("Pengaturan Gambar & Night Vision");
                        cols[1].add_space(4.0);
                        if !imaging_enabled {
                            cols[1].label(
                                egui::RichText::new("Kamera tidak melaporkan layanan Imaging/IR.")
                                    .small()
                                    .weak(),
                            );
                        }

                        cols[1].add_enabled_ui(imaging_enabled, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Mode IR Cut Filter:");
                                ui.selectable_value(
                                    &mut self.imaging.ir_cut_filter,
                                    "AUTO".to_string(),
                                    "AUTO",
                                );
                                ui.selectable_value(
                                    &mut self.imaging.ir_cut_filter,
                                    "ON".to_string(),
                                    "ON (Siang)",
                                );
                                ui.selectable_value(
                                    &mut self.imaging.ir_cut_filter,
                                    "OFF".to_string(),
                                    "OFF (Malam/IR)",
                                );
                            });

                            ui.add_space(6.0);
                            ui.add(
                                egui::Slider::new(&mut self.imaging.brightness, 0.0..=100.0)
                                    .text("Brightness"),
                            );
                            ui.add(
                                egui::Slider::new(&mut self.imaging.contrast, 0.0..=100.0)
                                    .text("Contrast"),
                            );

                            ui.add_space(8.0);
                            if ui.button("Terapkan Pengaturan Gambar & IR").clicked() {
                                self.trigger_apply_imaging(ctx);
                            }
                        });
                    });
                }
    }
}
