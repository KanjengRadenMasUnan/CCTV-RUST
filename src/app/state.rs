use chrono::Local;

use crate::config::{AppConfig, CameraConfig, CameraDriver};
use crate::discovery::DiscoveredCamera;
use super::{extract_rtsp_host, CameraSlot, V380App};

impl V380App {
    pub fn push_log(&mut self, msg: impl Into<String>) {
        let ts = Local::now().format("%H:%M:%S");
        self.logs.push(format!("[{}] {}", ts, msg.into()));
        if self.logs.len() > 200 {
            self.logs.remove(0);
        }
    }

    pub fn persist_all_cameras(&mut self) -> anyhow::Result<()> {
        if let Some(slot) = self.cameras.get_mut(self.selected_cam) {
            slot.config = self.config.clone();
        }
        let cfg = AppConfig {
            active_camera_id: self
                .cameras
                .get(self.selected_cam)
                .map(|c| c.id.clone()),
            cameras: self.cameras.iter().map(|c| c.config.clone()).collect(),
            ffmpeg_path: self.ffmpeg_path.clone(),
            mpv_path: self.mpv_path.clone(),
        };
        cfg.save()
    }

    pub fn select_camera_slot(&mut self, idx: usize) {
        if idx >= self.cameras.len() || idx == self.selected_cam {
            return;
        }
        if let Some(prev) = self.cameras.get_mut(self.selected_cam) {
            prev.config = self.config.clone();
            prev.connected = self.connected;
            prev.capabilities = self.capabilities.clone();
            prev.device_info = self.device_info.clone();
            prev.profiles = self.profiles.clone();
            prev.stream_uri = self.stream_uri.clone();
            prev.snapshot_uri = self.snapshot_uri.clone();
            prev.imaging = self.imaging.clone();
            prev.presets = self.presets.clone();
        }
        self.stop_live_preview();
        self.selected_cam = idx;
        if let Some(next) = self.cameras.get(idx) {
            self.config = next.config.clone();
            self.connected = next.connected;
            self.capabilities = next.capabilities.clone();
            self.device_info = next.device_info.clone();
            self.profiles = next.profiles.clone();
            self.stream_uri = next.stream_uri.clone();
            self.snapshot_uri = next.snapshot_uri.clone();
            self.imaging = next.imaging.clone();
            self.presets = next.presets.clone();
        }
        self.snapshot_tex = None;
        self.auto_snapshot = false;
        self.confirm_format_sd = false;
        self.confirm_factory_reset = false;
        let _ = self.persist_all_cameras();
    }

    fn next_camera_id(&self) -> (String, usize) {
        let mut seq = self
            .cameras
            .iter()
            .filter_map(|c| c.id.strip_prefix("cam-")?.parse::<usize>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let mut final_id = format!("cam-{}", seq);
        while self.cameras.iter().any(|c| c.id == final_id) {
            seq += 1;
            final_id = format!("cam-{}", seq);
        }
        (final_id, seq)
    }

    pub fn is_camera_registered(&self, ip: &str) -> bool {
        let target = ip.trim();
        if target.is_empty() {
            return false;
        }
        self.cameras.iter().enumerate().any(|(i, slot)| {
            let cfg = if i == self.selected_cam {
                &self.config
            } else {
                &slot.config
            };
            cfg.ip.trim() == target || extract_rtsp_host(&cfg.rtsp_main_url) == Some(target)
        })
    }

    pub fn add_discovered_camera(&mut self, cam: DiscoveredCamera) {
        if self.is_camera_registered(&cam.ip) {
            return;
        }
        let (final_id, _seq) = self.next_camera_id();
        let mut cfg = CameraConfig::default();
        cfg.id = final_id;
        cfg.label = format!("Kamera {}", cam.ip);
        cfg.ip = cam.ip.clone();
        cfg.onvif_path = cam.onvif_path.clone();
        if let Some(bp) = cam.binary_port {
            cfg.driver = CameraDriver::V380Legacy;
            cfg.binary_port = bp.to_string();
            cfg.onvif_port = cam.onvif_port.unwrap_or(8899).to_string();
        } else if let Some(op) = cam.onvif_port {
            cfg.driver = CameraDriver::Onvif;
            cfg.onvif_port = op.to_string();
        } else {
            cfg.driver = CameraDriver::RtspOnly;
            let rp = cam.rtsp_port.unwrap_or(554);
            cfg.rtsp_main_url = format!("rtsp://{}:{}/", cam.ip, rp);
        }
        if self.reuse_active_creds {
            cfg.username = self.config.username.clone();
            cfg.password = self.config.password.clone();
        } else if cfg.driver != CameraDriver::RtspOnly {
            cfg.username = "admin".to_string();
        }
        let label = cfg.label.clone();
        self.cameras.push(CameraSlot::from_config(cfg));
        let new_idx = self.cameras.len() - 1;
        self.select_camera_slot(new_idx);
        self.push_log(format!("Kamera dari scan LAN ditambahkan: {}.", label));
    }

    pub fn add_camera_slot(&mut self) {
        let (final_id, seq) = self.next_camera_id();
        let label = format!("Kamera {}", seq);
        let mut cfg = CameraConfig::default();
        cfg.id = final_id;
        cfg.label = label.clone();
        cfg.driver = CameraDriver::RtspOnly;
        self.cameras.push(CameraSlot::from_config(cfg));
        let new_idx = self.cameras.len() - 1;
        self.select_camera_slot(new_idx);
        self.push_log(format!("Kamera baru ditambahkan ({}).", label));
    }

    pub fn remove_selected_camera_slot(&mut self) {
        if self.cameras.len() <= 1 {
            return;
        }
        self.stop_live_preview();
        self.cameras.remove(self.selected_cam);
        let new_idx = self.selected_cam.min(self.cameras.len() - 1);
        self.selected_cam = new_idx;
        if let Some(next) = self.cameras.get(new_idx) {
            self.config = next.config.clone();
            self.connected = next.connected;
            self.capabilities = next.capabilities.clone();
            self.device_info = next.device_info.clone();
            self.profiles = next.profiles.clone();
            self.stream_uri = next.stream_uri.clone();
            self.snapshot_uri = next.snapshot_uri.clone();
            self.imaging = next.imaging.clone();
            self.presets = next.presets.clone();
        }
        self.snapshot_tex = None;
        self.auto_snapshot = false;
        self.confirm_format_sd = false;
        self.confirm_factory_reset = false;
        let _ = self.persist_all_cameras();
    }
}
