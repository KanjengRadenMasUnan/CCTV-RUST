use eframe::egui;

use crate::discovery::DiscoveredCamera;
use super::V380App;

impl V380App {
    pub fn show_sidebar_ui(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("left_sidebar")
            .resizable(true)
            .default_width(360.0)
            .min_width(320.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.add_space(4.0);
                        ui.heading("Daftar Kamera");
                        let mut switch_to: Option<usize> = None;
                        let cam_count = self.cameras.len();
                        ui.horizontal_wrapped(|ui| {
                            for (i, slot) in self.cameras.iter().enumerate() {
                                let label = if i == self.selected_cam {
                                    format!("● {}", slot.display_name())
                                } else {
                                    slot.display_name()
                                };
                                if ui.selectable_label(i == self.selected_cam, label).clicked() {
                                    switch_to = Some(i);
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.small_button("+ Tambah Kamera").clicked() {
                                self.add_camera_slot();
                            }
                            if cam_count > 1 && ui.small_button("Hapus Aktif").clicked() {
                                self.remove_selected_camera_slot();
                            }
                        });
                        if let Some(idx) = switch_to {
                            self.select_camera_slot(idx);
                        }

                        if !self.discovered.is_empty() {
                            ui.add_space(6.0);
                            ui.strong(format!("Hasil Scan LAN ({})", self.discovered.len()));
                            ui.checkbox(
                                &mut self.reuse_active_creds,
                                "Pakai username & password kamera aktif",
                            );
                            let mut to_add: Option<DiscoveredCamera> = None;
                            let snapshot = self.discovered.clone();
                            for cam in snapshot {
                                let registered = self.is_camera_registered(&cam.ip);
                                ui.horizontal(|ui| {
                                    ui.monospace(&cam.ip);
                                    ui.label(
                                        egui::RichText::new(cam.summary_badges())
                                            .small()
                                            .weak(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if registered {
                                                ui.label(
                                                    egui::RichText::new("Terdaftar")
                                                        .small()
                                                        .weak(),
                                                );
                                            } else if ui.small_button("+ Tambah").clicked() {
                                                to_add = Some(cam);
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(cam) = to_add {
                                self.add_discovered_camera(cam);
                            }
                        }
                        ui.separator();

                    self.show_sidebar_connection(ctx, ui);
                    self.show_sidebar_details(ctx, ui);
                });
            });
    }
}
