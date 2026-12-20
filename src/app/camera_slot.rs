use eframe::egui;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::config::CameraConfig;
use crate::onvif::{CameraCapabilities, DeviceInfo, ImagingInfo};

pub struct CameraSlot {
    pub id: String,
    pub config: CameraConfig,
    pub connected: bool,
    pub capabilities: CameraCapabilities,
    pub device_info: DeviceInfo,
    pub profiles: Vec<String>,
    pub stream_uri: String,
    pub snapshot_uri: String,
    pub imaging: ImagingInfo,
    pub presets: Vec<(String, String)>,
    pub live_streaming: bool,
    pub live_stop_flag: Option<Arc<AtomicBool>>,
    pub live_child: Option<Arc<Mutex<Option<Child>>>>,
    pub live_frame_slot: Arc<Mutex<Option<egui::ColorImage>>>,
    pub live_session_id: u64,
}

impl CameraSlot {
    pub fn from_config(config: CameraConfig) -> Self {
        let id = config.id.clone();
        Self {
            id,
            config,
            connected: false,
            capabilities: CameraCapabilities::default(),
            device_info: DeviceInfo::default(),
            profiles: Vec::new(),
            stream_uri: String::new(),
            snapshot_uri: String::new(),
            imaging: ImagingInfo::default(),
            presets: Vec::new(),
            live_streaming: false,
            live_stop_flag: None,
            live_child: None,
            live_frame_slot: Arc::new(Mutex::new(None)),
            live_session_id: 0,
        }
    }

    pub fn display_name(&self) -> String {
        if !self.config.label.trim().is_empty() {
            self.config.label.trim().to_string()
        } else if !self.config.ip.trim().is_empty() {
            self.config.ip.trim().to_string()
        } else {
            self.id.clone()
        }
    }

    pub fn stop_live(&mut self) {
        self.live_session_id = self.live_session_id.wrapping_add(1);
        if let Some(flag) = self.live_stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(child_handle) = self.live_child.take() {
            if let Ok(mut guard) = child_handle.lock() {
                if let Some(child) = guard.as_mut() {
                    let _ = child.kill();
                }
            }
        }
        if let Ok(mut slot) = self.live_frame_slot.lock() {
            *slot = None;
        }
        self.live_streaming = false;
    }
}

impl Drop for CameraSlot {
    fn drop(&mut self) {
        self.stop_live();
    }
}
