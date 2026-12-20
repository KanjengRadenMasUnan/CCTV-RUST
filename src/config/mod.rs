use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;

use crate::onvif::OnvifClient;

pub const CONFIG_PATH: &str = "v380_config.json";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CameraConfig {
    pub ip: String,
    pub onvif_port: String,
    pub binary_port: String,
    pub username: String,
    pub password: String,
    pub device_id: String,
    pub webcam_device: String,
    pub profile_token: String,
    pub video_source_token: String,
    pub custom_cmd_hex: String,
    pub custom_payload_hex: String,
}

impl CameraConfig {
    pub fn load() -> Self {
        fs::read_to_string(CONFIG_PATH)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        fs::write(CONFIG_PATH, json)?;
        Ok(())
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
