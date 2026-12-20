use eframe::egui;

use crate::app::{UiEvent, V380App};
use crate::config::{mask_rtsp_url, CameraDriver};
use crate::onvif::{CameraCapabilities, DeviceInfo, ImagingInfo};
use super::camera_onvif::spawn_connect;

impl V380App {
    pub fn trigger_connect(&mut self, ctx: &egui::Context) {
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        if cfg.driver == CameraDriver::RtspOnly {
            let main_url = cfg.rtsp_main_url.trim().to_string();
            if main_url.is_empty() {
                self.push_log("URL RTSP Mainstream wajib diisi untuk driver RTSP Direct.");
                return;
            }
            self.push_log(format!(
                "Menghubungkan RTSP Direct ke {}...",
                mask_rtsp_url(&main_url)
            ));
            let info = DeviceInfo {
                manufacturer: "RTSP".to_string(),
                model: if cfg.label.trim().is_empty() {
                    "Generic".to_string()
                } else {
                    cfg.label.trim().to_string()
                },
                firmware: "-".to_string(),
                serial_number: "-".to_string(),
                hardware_id: "-".to_string(),
            };
            let _ = tx.send(UiEvent::Connected {
                info,
                profiles: Vec::new(),
                video_source: String::new(),
                stream_uri: main_url,
                snapshot_uri: String::new(),
                imaging: ImagingInfo::default(),
                presets: Vec::new(),
                capabilities: CameraCapabilities {
                    has_ptz: false,
                    has_imaging: false,
                    has_presets: false,
                    ..CameraCapabilities::default()
                },
                resolved_endpoint: None,
            });
            ctx.request_repaint();
            return;
        }

        self.push_log(format!("Menghubungkan ke {}...", cfg.ip.trim()));

        spawn_connect(&self.rt, cfg, tx, ctx);
    }
}
