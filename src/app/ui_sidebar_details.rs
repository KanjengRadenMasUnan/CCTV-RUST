use eframe::egui;

use crate::config::CameraDriver;
use super::V380App;

impl V380App {
    pub fn show_sidebar_details(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
                        ui.separator();
                        ui.heading("2. Informasi Perangkat");
                        egui::Grid::new("dev_info_grid")
                            .num_columns(2)
                            .spacing([8.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("Manufacturer:");
                                ui.monospace(&self.device_info.manufacturer);
                                ui.end_row();

                                ui.label("Model / FW:");
                                ui.monospace(format!(
                                    "{} / {}",
                                    self.device_info.model, self.device_info.firmware
                                ));
                                ui.end_row();

                                ui.label("Serial / HW:");
                                ui.monospace(format!(
                                    "{} / {}",
                                    self.device_info.serial_number, self.device_info.hardware_id
                                ));
                                ui.end_row();
                            });

                        if self.config.driver == CameraDriver::V380Legacy {
                            ui.separator();
                            ui.heading("3. Penyimpanan MicroSD (Port Biner)");
                            ui.horizontal(|ui| {
                                if ui.button("Cek Status MicroSD").clicked() {
                                    self.trigger_storage_action(ctx, false);
                                }
                            });
                            ui.add_space(4.0);
                            ui.checkbox(
                                &mut self.confirm_format_sd,
                                "Konfirmasi hapus seluruh rekaman di MicroSD",
                            );
                            ui.add_enabled_ui(self.confirm_format_sd, |ui| {
                                let btn = egui::Button::new(
                                    egui::RichText::new("Format / Reset MicroSD")
                                        .color(egui::Color32::WHITE),
                                )
                                .fill(egui::Color32::from_rgb(180, 40, 40));
                                if ui.add(btn).clicked() {
                                    self.confirm_format_sd = false;
                                    self.trigger_storage_action(ctx, true);
                                }
                            });
                        }

                        if self.config.driver != CameraDriver::RtspOnly {
                            ui.separator();
                            ui.heading("4. Sistem");
                            ui.horizontal(|ui| {
                                if ui.button("Reboot Kamera").clicked() {
                                    self.trigger_system_onvif(ctx, "reboot");
                                }
                            });
                            ui.add_space(4.0);
                            ui.checkbox(
                                &mut self.confirm_factory_reset,
                                "Konfirmasi Factory Reset perangkat",
                            );
                            ui.add_enabled_ui(self.confirm_factory_reset, |ui| {
                                ui.horizontal(|ui| {
                                    if ui.button("Soft Reset (Jaga Wi-Fi)").clicked() {
                                        self.confirm_factory_reset = false;
                                        self.trigger_system_onvif(ctx, "soft-reset");
                                    }
                                    if ui.button("Hard Reset (Pabrik)").clicked() {
                                        self.confirm_factory_reset = false;
                                        self.trigger_system_onvif(ctx, "hard-reset");
                                    }
                                });
                            });
                        }

                        if self.config.driver == CameraDriver::V380Legacy {
                            ui.add_space(6.0);
                            ui.label("Kirim Paket Biner Mentah (Port 8800):");
                            ui.horizontal(|ui| {
                                ui.label("CMD Hex:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.config.custom_cmd_hex)
                                        .hint_text("012D")
                                        .desired_width(65.0),
                                );
                                ui.label("Payload:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.config.custom_payload_hex)
                                        .hint_text("00000000...")
                                        .desired_width(120.0),
                                );
                            });
                            if ui.button("Kirim Perintah Biner").clicked() {
                                self.trigger_custom_binary(ctx);
                            }
                        }
    }
}
