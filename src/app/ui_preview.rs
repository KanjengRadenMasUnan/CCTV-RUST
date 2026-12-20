use eframe::egui;

use crate::config::CameraDriver;
use super::V380App;

impl V380App {
    pub fn show_central_panel(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Live Preview & Pemutar Video");
                ui.horizontal_wrapped(|ui| {
                    if self.live_streaming {
                        let stop_btn = egui::Button::new(
                            egui::RichText::new("Hentikan Live Video").color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(180, 40, 40));
                        if ui.add(stop_btn).clicked() {
                            self.stop_live_preview();
                            self.push_log("Live video dihentikan.");
                        }
                    } else {
                        let start_btn = egui::Button::new(
                            egui::RichText::new("Mulai Live Video").color(egui::Color32::WHITE),
                        )
                        .fill(egui::Color32::from_rgb(35, 134, 54));
                        if ui.add(start_btn).clicked() {
                            self.start_live_preview(ctx);
                        }
                    }
                    if ui.button("Buka RTSP Low-Latency (mpv)").clicked() {
                        self.trigger_rtsp_mpv();
                    }
                    if self.config.driver == CameraDriver::V380Legacy {
                        ui.separator();
                        if ui.button("Live Stream HD (Port 8800 -> mpv)").clicked() {
                            self.trigger_stream_mpv(ctx, false);
                        }
                        if ui.button("Live Stream SD (mpv)").clicked() {
                            self.trigger_stream_mpv(ctx, true);
                        }
                    }
                    ui.separator();
                    if ui.button("Ambil 1 Snapshot").clicked() {
                        self.stop_live_preview();
                        self.trigger_snapshot(ctx);
                    }
                    ui.separator();
                    let (audio_text, audio_color) = if self.audio_enabled {
                        ("Suara: ON", egui::Color32::from_rgb(35, 134, 54))
                    } else {
                        ("Suara: OFF", egui::Color32::from_rgb(95, 95, 95))
                    };
                    let audio_btn = egui::Button::new(
                        egui::RichText::new(audio_text).color(egui::Color32::WHITE),
                    )
                    .fill(audio_color);
                    if ui.add(audio_btn).clicked() {
                        self.toggle_audio(ctx);
                    }
                    let fs_btn = egui::Button::new(
                        egui::RichText::new("Fullscreen Video").color(egui::Color32::WHITE),
                    )
                    .fill(egui::Color32::from_rgb(31, 111, 235));
                    if ui.add(fs_btn).clicked() {
                        self.set_video_fullscreen(true);
                    }
                });

                ui.add_space(6.0);
                egui::Frame::dark_canvas(ui.style())
                    .inner_margin(egui::Margin::same(0.0))
                    .show(ui, |ui| {
                        let avail_width = ui.available_width();
                        let preview_height = (avail_width * 9.0 / 16.0).clamp(320.0, 560.0);
                        let box_size = egui::vec2(avail_width, preview_height);
                        ui.set_min_size(box_size);

                        if let Some(tex) = &self.snapshot_tex {
                            let resp = ui.add(
                                egui::Image::new((tex.id(), box_size))
                                    .sense(egui::Sense::click()),
                            );
                            if resp.double_clicked() {
                                self.set_video_fullscreen(true);
                            }
                        } else {
                            ui.centered_and_justified(|ui| {
                                ui.label("Belum ada frame preview. Scan QR atau hubungkan kamera.");
                            });
                        }
                    });
                self.show_controls_ui(ctx, ui);
            });
        });
    }
}
