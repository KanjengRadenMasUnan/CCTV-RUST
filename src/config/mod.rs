use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::onvif::OnvifClient;

pub const LEGACY_CONFIG_PATH: &str = "v380_config.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CameraDriver {
    RtspOnly,
    #[default]
    Onvif,
    V380Legacy,
}

impl CameraDriver {
    pub fn label(&self) -> &'static str {
        match self {
            CameraDriver::RtspOnly => "RTSP Direct",
            CameraDriver::Onvif => "ONVIF Generic",
            CameraDriver::V380Legacy => "V380 Legacy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RtspTransport {
    #[default]
    Tcp,
    Udp,
    Auto,
}

impl RtspTransport {
    pub fn label(&self) -> &'static str {
        match self {
            RtspTransport::Tcp => "TCP",
            RtspTransport::Udp => "UDP",
            RtspTransport::Auto => "Auto",
        }
    }

    pub fn ffmpeg_arg(&self) -> Option<&'static str> {
        match self {
            RtspTransport::Tcp => Some("tcp"),
            RtspTransport::Udp => Some("udp"),
            RtspTransport::Auto => None,
        }
    }

    pub fn mpv_arg(&self) -> Option<&'static str> {
        match self {
            RtspTransport::Tcp => Some("--rtsp-transport=tcp"),
            RtspTransport::Udp => Some("--rtsp-transport=udp"),
            RtspTransport::Auto => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CameraConfig {
    pub id: String,
    pub label: String,
    pub driver: CameraDriver,
    pub ip: String,
    pub onvif_port: String,
    pub binary_port: String,
    pub username: String,
    pub password: String,
    pub device_id: String,
    pub webcam_device: String,
    pub profile_token: String,
    pub video_source_token: String,
    pub rtsp_main_url: String,
    pub rtsp_sub_url: String,
    pub rtsp_transport: RtspTransport,
    pub custom_cmd_hex: String,
    pub custom_payload_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub cameras: Vec<CameraConfig>,
    pub active_camera_id: Option<String>,
    pub ffmpeg_path: Option<String>,
    pub mpv_path: Option<String>,
}

pub fn config_file_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let trimmed = appdata.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("v380-ctl").join("config.json");
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed).join("v380-ctl").join("config.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let trimmed = home.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed)
                    .join(".config")
                    .join("v380-ctl")
                    .join("config.json");
            }
        }
    }
    PathBuf::from(LEGACY_CONFIG_PATH)
}

pub fn mask_rtsp_url(url: &str) -> String {
    if let Some(rest) = url.strip_prefix("rtsp://") {
        if let Some(at_idx) = rest.rfind('@') {
            return format!("rtsp://***:***@{}", &rest[at_idx + 1..]);
        }
    }
    url.to_string()
}

fn ensure_camera_defaults(cam: &mut CameraConfig) {
    if cam.id.trim().is_empty() {
        cam.id = "cam-1".to_string();
    }
    if cam.label.trim().is_empty() {
        cam.label = if !cam.ip.trim().is_empty() {
            cam.ip.trim().to_string()
        } else {
            "Kamera 1".to_string()
        };
    }
}

impl AppConfig {
    pub fn load() -> Self {
        let path = config_file_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<AppConfig>(&content) {
                for cam in &mut cfg.cameras {
                    ensure_camera_defaults(cam);
                }
                if cfg.cameras.is_empty() {
                    let mut def = CameraConfig::default();
                    ensure_camera_defaults(&mut def);
                    cfg.active_camera_id = Some(def.id.clone());
                    cfg.cameras.push(def);
                }
                return cfg;
            }
        }

        if let Ok(legacy_content) = fs::read_to_string(LEGACY_CONFIG_PATH) {
            if let Ok(mut cam) = serde_json::from_str::<CameraConfig>(&legacy_content) {
                if !cam.device_id.trim().is_empty() || !cam.binary_port.trim().is_empty() {
                    cam.driver = CameraDriver::V380Legacy;
                }
                ensure_camera_defaults(&mut cam);
                let cfg = AppConfig {
                    active_camera_id: Some(cam.id.clone()),
                    cameras: vec![cam],
                    ffmpeg_path: None,
                    mpv_path: None,
                };
                let _ = cfg.save();
                return cfg;
            }
        }

        let mut def = CameraConfig::default();
        ensure_camera_defaults(&mut def);
        AppConfig {
            active_camera_id: Some(def.id.clone()),
            cameras: vec![def],
            ffmpeg_path: None,
            mpv_path: None,
        }
    }

    pub fn save(&self) -> Result<()> {
        let path = config_file_path();
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    pub fn primary_camera(&self) -> CameraConfig {
        if let Some(id) = &self.active_camera_id {
            if let Some(cam) = self.cameras.iter().find(|c| c.id == *id) {
                return cam.clone();
            }
        }
        self.cameras.first().cloned().unwrap_or_default()
    }

    pub fn set_primary_camera(&mut self, cam: CameraConfig) {
        let id = cam.id.clone();
        if let Some(existing) = self.cameras.iter_mut().find(|c| c.id == id) {
            *existing = cam;
        } else {
            self.cameras.push(cam);
        }
        self.active_camera_id = Some(id);
    }
}

impl CameraConfig {
    pub fn save(&self) -> Result<()> {
        let mut app_cfg = AppConfig::load();
        app_cfg.set_primary_camera(self.clone());
        app_cfg.save()
    }

    pub fn parsed_onvif_port(&self) -> Result<u16> {
        let p = self.onvif_port.trim();
        if p.is_empty() {
            bail!("Port ONVIF wajib diisi (contoh: 8899)");
        }
        p.parse::<u16>()
            .context("Port ONVIF harus berupa angka 1-65535")
    }

    pub fn parsed_binary_port(&self) -> Result<u16> {
        let p = self.binary_port.trim();
        if p.is_empty() {
            bail!("Port Biner V380 wajib diisi (contoh: 8800)");
        }
        p.parse::<u16>()
            .context("Port Biner V380 harus berupa angka 1-65535")
    }

    pub fn parsed_device_id(&self) -> Result<u32> {
        let id = self.device_id.trim();
        if id.is_empty() {
            bail!("Device ID (8-9 digit angka kamera) wajib diisi");
        }
        id.parse::<u32>()
            .context("Device ID harus berupa angka (contoh: 58291042)")
    }

    pub fn make_onvif(&self) -> Result<OnvifClient> {
        if self.ip.trim().is_empty() {
            bail!("IP Kamera wajib diisi");
        }
        if self.username.trim().is_empty() {
            bail!("Username wajib diisi");
        }
        let port = self.parsed_onvif_port()?;
        Ok(OnvifClient::new(
            self.ip.trim(),
            port,
            self.username.trim(),
            &self.password,
        ))
    }
}
