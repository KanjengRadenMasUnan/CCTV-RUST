pub mod events;

pub use events::UiEvent;

use chrono::Local;
use eframe::egui;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

use crate::config::{CameraConfig, CONFIG_PATH};
use crate::onvif::{DeviceInfo, ImagingInfo};

pub struct V380App {
    pub rt: Arc<Runtime>,
    pub tx: Sender<UiEvent>,
    pub rx: Receiver<UiEvent>,

    pub config: CameraConfig,
    pub show_password: bool,
    pub connected: bool,

    pub device_info: DeviceInfo,
    pub profiles: Vec<String>,
    pub stream_uri: String,
    pub snapshot_uri: String,
    pub imaging: ImagingInfo,
    pub presets: Vec<(String, String)>,
    pub new_preset_name: String,

    pub ptz_speed: f32,
    pub ptz_step_ms: u64,

    pub snapshot_tex: Option<egui::TextureHandle>,
    pub live_streaming: bool,
    pub live_stop_flag: Option<Arc<AtomicBool>>,
    pub auto_snapshot: bool,
    pub snapshot_interval_ms: u64,
    pub last_snapshot_req: Instant,
    pub snapshot_in_flight: bool,

    pub confirm_format_sd: bool,
    pub confirm_factory_reset: bool,

    pub logs: Vec<String>,
}

impl V380App {
    pub fn new(_cc: &eframe::CreationContext<'_>, rt: Arc<Runtime>) -> Self {
        let (tx, rx) = channel();

        let config = CameraConfig::load();

        let mut app = Self {
            rt,
            tx,
            rx,
            config,
            show_password: false,
            connected: false,
            device_info: DeviceInfo::default(),
            profiles: Vec::new(),
            stream_uri: String::new(),
            snapshot_uri: String::new(),
            imaging: ImagingInfo::default(),
            presets: Vec::new(),
            new_preset_name: String::new(),
            ptz_speed: 0.5,
            ptz_step_ms: 500,
            snapshot_tex: None,
            live_streaming: false,
            live_stop_flag: None,
            auto_snapshot: false,
            snapshot_interval_ms: 1000,
            last_snapshot_req: Instant::now() - Duration::from_secs(10),
            snapshot_in_flight: false,
            confirm_format_sd: false,
            confirm_factory_reset: false,
            logs: Vec::new(),
        };

        app.push_log(
            "Siap. Scan QR kamera/aplikasi untuk koneksi otomatis, atau isi parameter manual.",
        );
        app
    }

    pub fn push_log(&mut self, msg: impl Into<String>) {
        let ts = Local::now().format("%H:%M:%S");
        self.logs.push(format!("[{}] {}", ts, msg.into()));
        if self.logs.len() > 200 {
            self.logs.remove(0);
        }
    }

}

impl eframe::App for V380App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {

        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V)) {
            self.trigger_qr_clipboard(ctx);
        }

        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                UiEvent::Log(msg) => self.push_log(msg),
                UiEvent::QrAutoProvisioned { qr, found_ip } => {
                    if let Some(id) = qr.device_id {
                        self.config.device_id = id;
                    }
                    if let Some(user) = qr.username {
                        self.config.username = user;
                    } else if self.config.username.trim().is_empty() {
                        self.config.username = "admin".to_string();
                    }
                    if let Some(pass) = qr.password {
                        self.config.password = pass;
                    }
                    if self.config.onvif_port.trim().is_empty() {
                        self.config.onvif_port = "8899".to_string();
                    }
                    if self.config.binary_port.trim().is_empty() {
                        self.config.binary_port = "8800".to_string();
                    }
                    if let Some(ip) = found_ip {
                        self.config.ip = ip;
                    }

                    let _ = self.config.save();

                    if !self.config.ip.trim().is_empty() {
                        self.trigger_connect(ctx);
                    } else {
                        self.push_log(
                            "Parameter QR sudah diisikan. Isi IP kamera secara manual jika berbeda subnet.",
                        );
                    }
                }
                UiEvent::Connected {
                    info,
                    profiles,
                    video_source,
                    stream_uri,
                    snapshot_uri,
                    imaging,
                    presets,
                } => {
                    self.connected = true;
                    if self.config.profile_token.trim().is_empty() {
                        if let Some(first) = profiles.first() {
                            self.config.profile_token = first.clone();
                        }
                    }
                    if self.config.video_source_token.trim().is_empty() {
                        self.config.video_source_token = video_source;
                    }
                    if self.config.device_id.trim().is_empty() {
                        let digits: String = info
                            .serial_number
                            .chars()
                            .filter(|c| c.is_ascii_digit())
                            .collect();
                        if (7..=12).contains(&digits.len()) {
                            self.config.device_id = digits;
                        }
                    }
                    self.device_info = info;
                    self.profiles = profiles;
                    self.stream_uri = stream_uri;
                    self.snapshot_uri = snapshot_uri;
                    self.imaging = imaging;
                    self.presets = presets;
                    let _ = self.config.save();
                    self.push_log("Terhubung ke kamera. Profil, token, dan setting gambar dimuat.");
                    self.start_live_preview(ctx);
                }
                UiEvent::ImagingUpdated(img) => self.imaging = img,
                UiEvent::PresetsUpdated(list) => self.presets = list,
                UiEvent::SnapshotFrame(img) => {
                    self.snapshot_in_flight = false;
                    if let Some(tex) = &mut self.snapshot_tex {
                        tex.set(img, egui::TextureOptions::LINEAR);
                    } else {
                        self.snapshot_tex = Some(ctx.load_texture(
                            "snapshot_preview",
                            img,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                }
                UiEvent::SnapshotFailed(err) => {
                    self.snapshot_in_flight = false;
                    self.auto_snapshot = false;
                    self.push_log(format!("Snapshot berhenti: {}", err));
                }
                UiEvent::LiveStreamStopped(err) => {
                    self.live_streaming = false;
                    self.live_stop_flag = None;
                    self.push_log(err);
                }
            }
        }

        if self.auto_snapshot
            && !self.snapshot_in_flight
            && self.last_snapshot_req.elapsed() >= Duration::from_millis(self.snapshot_interval_ms)
        {
            self.trigger_snapshot(ctx);
        }

        if self.auto_snapshot || self.snapshot_in_flight {
            ctx.request_repaint_after(Duration::from_millis(150));
        }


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

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Simpan Konfigurasi").clicked() {
                        match self.config.save() {
                            Ok(()) => {
                                self.push_log(format!("Konfigurasi disimpan ke {}", CONFIG_PATH))
                            }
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


        egui::SidePanel::left("left_sidebar")
            .resizable(true)
            .default_width(360.0)
            .min_width(320.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(4.0);
                    ui.heading("Koneksi Cepat via QR Code");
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
                    ui.heading("1. Input Koneksi & Kredensial");
                    ui.add_space(4.0);

                    egui::Grid::new("conn_grid")
                        .num_columns(2)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("IP Kamera:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.config.ip)
                                    .hint_text("Auto dari QR / 192.168.1.101")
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

                            ui.label("Port Biner V380:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.config.binary_port)
                                    .hint_text("8800")
                                    .desired_width(195.0),
                            );
                            ui.end_row();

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
                                    .small_button(if self.show_password { "Tutup" } else { "Lihat" })
                                    .clicked()
                                {
                                    self.show_password = !self.show_password;
                                }
                            });
                            ui.end_row();

                            ui.label("Device ID (8-9 digit):");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.config.device_id)
                                    .hint_text("Terisi otomatis dari QR")
                                    .desired_width(195.0),
                            );
                            ui.end_row();

                            ui.label("Profile Token:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.config.profile_token)
                                    .hint_text("Auto (mis. PROFILE_000)")
                                    .desired_width(195.0),
                            );
                            ui.end_row();

                            ui.label("Video Source Token:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.config.video_source_token)
                                    .hint_text("Auto (mis. V_SRC_000)")
                                    .desired_width(195.0),
                            );
                            ui.end_row();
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

                    ui.separator();
                    ui.heading("4. Sistem & Paket Hex Kustom");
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
                    ui.add_space(8.0);
                });
            });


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
                    ui.separator();
                    if ui.button("Live Stream HD (Port 8800 -> mpv)").clicked() {
                        self.trigger_stream_mpv(ctx, false);
                    }
                    if ui.button("Live Stream SD (mpv)").clicked() {
                        self.trigger_stream_mpv(ctx, true);
                    }
                    ui.separator();
                    if ui.button("Ambil 1 Snapshot").clicked() {
                        self.stop_live_preview();
                        self.trigger_snapshot(ctx);
                    }
                });

                ui.add_space(6.0);
                egui::Frame::dark_canvas(ui.style()).show(ui, |ui| {
                    let preview_height = 290.0;
                    let avail_width = ui.available_width();
                    ui.set_min_size(egui::vec2(avail_width, preview_height));

                    if let Some(tex) = &self.snapshot_tex {
                        let tex_size = tex.size_vec2();
                        let scale = (avail_width / tex_size.x)
                            .min(preview_height / tex_size.y)
                            .min(1.0);
                        ui.centered_and_justified(|ui| {
                            ui.image((tex.id(), tex_size * scale));
                        });
                    } else {
                        ui.centered_and_justified(|ui| {
                            ui.label("Belum ada frame preview. Scan QR atau hubungkan kamera.");
                        });
                    }
                });

                ui.add_space(10.0);
                ui.separator();

                ui.columns(2, |cols| {

                    cols[0].heading("Kontrol Motor PTZ & Preset");
                    cols[0].add_space(4.0);

                    egui::Grid::new("ptz_dpad")
                        .spacing([6.0, 6.0])
                        .show(&mut cols[0], |ui| {
                            ui.label("");
                            if ui.add_sized([76.0, 32.0], egui::Button::new("Atas")).clicked() {
                                self.trigger_ptz_step(ctx, 0.0, self.ptz_speed, "Atas");
                            }
                            ui.label("");
                            ui.end_row();

                            if ui.add_sized([76.0, 32.0], egui::Button::new("Kiri")).clicked() {
                                self.trigger_ptz_step(ctx, -self.ptz_speed, 0.0, "Kiri");
                            }
                            if ui.add_sized([76.0, 32.0], egui::Button::new("Home")).clicked() {
                                self.trigger_ptz_command(ctx, "home");
                            }
                            if ui.add_sized([76.0, 32.0], egui::Button::new("Kanan")).clicked() {
                                self.trigger_ptz_step(ctx, self.ptz_speed, 0.0, "Kanan");
                            }
                            ui.end_row();

                            ui.label("");
                            if ui.add_sized([76.0, 32.0], egui::Button::new("Bawah")).clicked() {
                                self.trigger_ptz_step(ctx, 0.0, -self.ptz_speed, "Bawah");
                            }
                            if ui.add_sized([76.0, 32.0], egui::Button::new("STOP")).clicked() {
                                self.trigger_ptz_command(ctx, "stop");
                            }
                            ui.end_row();
                        });

                    cols[0].add_space(6.0);
                    cols[0].add(
                        egui::Slider::new(&mut self.ptz_speed, 0.1..=1.0).text("Kecepatan Motor"),
                    );
                    cols[0].add(
                        egui::Slider::new(&mut self.ptz_step_ms, 200..=1500)
                            .text("Durasi Gerak (ms)"),
                    );

                    cols[0].add_space(6.0);
                    cols[0].strong("Posisi Preset Tersimpan:");
                    cols[0].horizontal(|ui| {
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
                        cols[0].horizontal(|ui| {
                            ui.label(format!("[{}] {}", tok, name));
                            if ui.small_button("Arahkan").clicked() {
                                self.trigger_preset_goto(ctx, tok);
                            }
                        });
                    }


                    cols[1].heading("Pengaturan Gambar & Night Vision");
                    cols[1].add_space(4.0);

                    cols[1].horizontal(|ui| {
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

                    cols[1].add_space(6.0);
                    cols[1].add(
                        egui::Slider::new(&mut self.imaging.brightness, 0.0..=100.0)
                            .text("Brightness"),
                    );
                    cols[1].add(
                        egui::Slider::new(&mut self.imaging.contrast, 0.0..=100.0)
                            .text("Contrast"),
                    );

                    cols[1].add_space(8.0);
                    if cols[1].button("Terapkan Pengaturan Gambar & IR").clicked() {
                        self.trigger_apply_imaging(ctx);
                    }
                });
            });
        });
    }
}

impl Drop for V380App {
    fn drop(&mut self) {
        self.stop_live_preview();
    }
}

