use eframe::egui;

use crate::config::config_file_path;
use super::V380App;

impl V380App {
    pub fn show_fullscreen_ui(&mut self, ctx: &egui::Context) {
            egui::CentralPanel::default()
                .frame(egui::Frame::none().fill(egui::Color32::BLACK))
                .show(ctx, |ui| {
                    let screen_size = ui.available_size();
                    if let Some(tex) = &self.snapshot_tex {
                        let resp = ui.add(
                            egui::Image::new((tex.id(), screen_size))
                                .sense(egui::Sense::click()),
                        );
                        if resp.double_clicked() {
                            self.set_video_fullscreen(false);
                        }
                    } else {
                        ui.centered_and_justified(|ui| {
                            ui.colored_label(
                                egui::Color32::WHITE,
                                "Menunggu stream video...",
                            );
                        });
                    }

                    egui::Area::new(egui::Id::new("fullscreen_video_overlay"))
                        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-16.0, 16.0))
                        .show(ctx, |ui| {
                            egui::Frame::popup(ui.style())
                                .fill(egui::Color32::from_rgba_unmultiplied(15, 15, 15, 200))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if self.live_streaming {
                                            if ui.button("Hentikan Video").clicked() {
                                                self.stop_live_preview();
                                            }
                                        } else if ui.button("Mulai Video").clicked() {
                                            self.start_live_preview(ctx);
                                        }
                                        let audio_label = if self.audio_enabled {
                                            "Suara: ON"
                                        } else {
                                            "Suara: OFF"
                                        };
                                        if ui.button(audio_label).clicked() {
                                            self.toggle_audio(ctx);
                                        }
                                        if ui.button("Keluar Fullscreen (ESC)").clicked() {
                                            self.set_video_fullscreen(false);
                                        }
                                    });
                                });
                        });
                });
            return;
    }

    pub fn show_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.heading("V380 CCTV Control Center");
                ui.separator();

                let (status_text, status_color) = if self.connected {
                    ("TERHUBUNG", egui::Color32::from_rgb(46, 160, 67))
                } else {
                    ("BELUM TERHUBUNG", egui::Color32::from_rgb(160, 160, 160))
                };
                ui.colored_label(status_color, format!("● {}", status_text));
                ui.separator();
                let sidebar_label = if self.show_sidebar {
                    "Tutup Input"
                } else {
                    "Buka Input"
                };
                if ui.button(sidebar_label).clicked() {
                    self.show_sidebar = !self.show_sidebar;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Simpan Konfigurasi").clicked() {
                        match self.persist_all_cameras() {
                            Ok(()) => self.push_log(format!(
                                "Konfigurasi disimpan ke {}",
                                config_file_path().display()
                            )),
                            Err(e) => self.push_log(format!("Gagal menyimpan konfigurasi: {}", e)),
                        }
                    }
                    if ui.button("Scan LAN").clicked() {
                        self.trigger_discover(ctx);
                    }
                    if ui.button("Hubungkan & Sinkronkan").clicked() {
                        self.trigger_connect(ctx);
                    }
                });
            });
            ui.add_space(4.0);
        });
    }

    pub fn show_log_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("log_panel")
            .resizable(true)
            .default_height(130.0)
            .min_height(80.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("Log Aktivitas & Respons Protokol");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Bersihkan Log").clicked() {
                            self.logs.clear();
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &self.logs {
                            ui.monospace(line);
                        }
                    });
            });
    }
}
