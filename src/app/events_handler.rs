use eframe::egui;

use crate::config::CameraDriver;
use super::{UiEvent, V380App};

impl V380App {
    pub fn handle_ui_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                UiEvent::Log(msg) => self.push_log(msg),
                UiEvent::Discovered(items) => {
                    self.discovered = items;
                }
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

                    let _ = self.persist_all_cameras();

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
                    capabilities,
                    resolved_endpoint,
                } => {
                    self.connected = true;
                    if let Some((new_ip, new_port, new_path)) = resolved_endpoint {
                        self.push_log(format!(
                            "Endpoint kamera diperbarui otomatis (DHCP) -> {}:{}",
                            new_ip, new_port
                        ));
                        self.config.ip = new_ip;
                        self.config.onvif_port = new_port;
                        self.config.onvif_path = new_path;
                    }
                    if self.config.profile_token.trim().is_empty()
                        || (!profiles.is_empty()
                            && !profiles.contains(&self.config.profile_token.trim().to_string()))
                    {
                        if let Some(first) = profiles.first() {
                            self.config.profile_token = first.clone();
                        }
                    }
                    if self.config.video_source_token.trim().is_empty() {
                        self.config.video_source_token = video_source;
                    }
                    if info.serial_number != "-" && !info.serial_number.trim().is_empty() {
                        self.config.serial_number = info.serial_number.trim().to_string();
                    }
                    if self.config.driver == CameraDriver::V380Legacy
                        && self.config.device_id.trim().is_empty()
                    {
                        let digits: String = info
                            .serial_number
                            .chars()
                            .filter(|c| c.is_ascii_digit())
                            .collect();
                        if (7..=12).contains(&digits.len()) {
                            self.config.device_id = digits;
                        }
                    }
                    self.capabilities = capabilities;
                    self.device_info = info;
                    self.profiles = profiles;
                    self.stream_uri = stream_uri;
                    self.snapshot_uri = snapshot_uri;
                    self.imaging = imaging;
                    self.presets = presets;
                    let _ = self.persist_all_cameras();
                    self.push_log(
                        "Terhubung ke kamera. Profil, token, dan setting gambar dimuat.",
                    );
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
                UiEvent::LiveStreamStopped {
                    session_id,
                    message,
                } => {
                    if session_id == self.live_session_id {
                        self.live_streaming = false;
                        self.live_stop_flag = None;
                        self.live_child = None;
                        self.stop_live_audio();
                        self.push_log(message);
                    }
                }
                UiEvent::AudioStopped {
                    session_id,
                    message,
                } => {
                    if session_id == self.audio_session_id {
                        self.audio_stop_flag = None;
                        self.audio_child = None;
                        self.audio_enabled = false;
                        self.push_log(message);
                    }
                }
            }
        }
    }
}
