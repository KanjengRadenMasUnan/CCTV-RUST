use eframe::egui;

use crate::config::{CameraDriver, RtspTransport};
use super::V380App;

impl V380App {
    pub fn show_sidebar_connection(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
                        ui.heading("1. Driver & Input Koneksi");
                        ui.add_space(4.0);

                        ui.horizontal(|ui| {
                            ui.label("Driver:");
                            for drv in [
                                CameraDriver::RtspOnly,
                                CameraDriver::Onvif,
                                CameraDriver::V380Legacy,
                            ] {
                                ui.selectable_value(&mut self.config.driver, drv, drv.label());
                            }
                        });
                        ui.add_space(4.0);

                        if self.config.driver == CameraDriver::V380Legacy {
                            ui.heading("Koneksi Cepat via QR Code (V380)");
                            ui.label("Scan QR stiker CCTV atau QR Share dari aplikasi V380:");
                            ui.add_space(4.0);

                            ui.horizontal_wrapped(|ui| {
                                if ui.button("Pilih Gambar QR").clicked() {
                                    self.trigger_qr_file(ctx);
                                }
                                if ui.button("Paste QR (Ctrl+V)").clicked() {
                                    self.trigger_qr_clipboard(ctx);
                                }
                                if ui.button("Scan Webcam").clicked() {
                                    self.trigger_qr_webcam(ctx);
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("Device Webcam:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.config.webcam_device)
                                        .hint_text("/dev/video0")
                                        .desired_width(140.0),
                                );
                            });
                            ui.separator();
                        }

                        egui::Grid::new("conn_grid")
                            .num_columns(2)
                            .spacing([8.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("Label Kamera:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.config.label)
                                        .hint_text("Contoh: Kamera Depan")
                                        .desired_width(195.0),
                                );
                                ui.end_row();

                                if self.config.driver == CameraDriver::RtspOnly {
                                    ui.label("URL RTSP Main:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.rtsp_main_url)
                                            .hint_text("rtsp://ip:554/stream1")
                                            .desired_width(195.0),
                                    );
                                    ui.end_row();

                                    ui.label("URL RTSP Sub:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.rtsp_sub_url)
                                            .hint_text("Opsional")
                                            .desired_width(195.0),
                                    );
                                    ui.end_row();
                                } else {
                                    ui.label("IP Kamera:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.ip)
                                            .hint_text("Auto / 192.168.1.101")
                                            .desired_width(195.0),
                                    );
                                    ui.end_row();

                                    ui.label("Port ONVIF:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.onvif_port)
                                            .hint_text("8899")
                                            .desired_width(195.0),
                                    );
                                    ui.end_row();
                                }

                                ui.label("Transport RTSP:");
                                ui.horizontal(|ui| {
                                    for tr in [
                                        RtspTransport::Tcp,
                                        RtspTransport::Udp,
                                        RtspTransport::Auto,
                                    ] {
                                        ui.selectable_value(
                                            &mut self.config.rtsp_transport,
                                            tr,
                                            tr.label(),
                                        );
                                    }
                                });
                                ui.end_row();

                                if self.config.driver == CameraDriver::V380Legacy {
                                    ui.label("Port Biner V380:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.binary_port)
                                            .hint_text("8800")
                                            .desired_width(195.0),
                                    );
                                    ui.end_row();
                                }

                                ui.label("Username:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.config.username)
                                        .hint_text("admin")
                                        .desired_width(195.0),
                                );
                                ui.end_row();

                                ui.label("Password:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.password)
                                            .password(!self.show_password)
                                            .hint_text("Password kamera")
                                            .desired_width(146.0),
                                    );
                                    if ui
                                        .small_button(if self.show_password {
                                            "Tutup"
                                        } else {
                                            "Lihat"
                                        })
                                        .clicked()
                                    {
                                        self.show_password = !self.show_password;
                                    }
                                });
                                ui.end_row();

                                if self.config.driver == CameraDriver::V380Legacy {
                                    ui.label("Device ID (8-9 digit):");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.device_id)
                                            .hint_text("Terisi otomatis dari QR")
                                            .desired_width(195.0),
                                    );
                                    ui.end_row();
                                }

                                if self.config.driver != CameraDriver::RtspOnly {
                                    ui.label("Profile Token:");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.config.profile_token)
                                            .hint_text("Auto (mis. PROFILE_000)")
                                            .desired_width(195.0),
                                    );
                                    ui.end_row();

                                    ui.label("Video Source Token:");
                                    ui.add(
                                        egui::TextEdit::singleline(
                                            &mut self.config.video_source_token,
                                        )
                                        .hint_text("Auto (mis. V_SRC_000)")
                                        .desired_width(195.0),
                                    );
                                    ui.end_row();
                                }
                            });

                        if !self.profiles.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label("Profil Terdeteksi:");
                                for p in &self.profiles {
                                    if ui
                                        .selectable_label(self.config.profile_token == *p, p)
                                        .clicked()
                                    {
                                        self.config.profile_token = p.clone();
                                    }
                                }
                            });
                        }

    }
}
