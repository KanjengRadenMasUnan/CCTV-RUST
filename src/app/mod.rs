mod frame;
pub mod camera_slot;
pub mod events;
mod events_handler;
mod state;
mod ui_controls;
mod ui_preview;
mod ui_sidebar;
mod ui_sidebar_conn;
mod ui_sidebar_details;
mod ui_top;


pub use camera_slot::CameraSlot;
pub use events::UiEvent;

use eframe::egui;
use std::process::Child;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

use crate::config::{AppConfig, CameraConfig};
use crate::discovery::DiscoveredCamera;
use crate::onvif::{CameraCapabilities, DeviceInfo, ImagingInfo};

fn extract_rtsp_host(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("rtsp://")
        .or_else(|| url.strip_prefix("rtsps://"))?;
    let authority = rest.split(['/', '?']).next().unwrap_or(rest);
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, hp)| hp)
        .unwrap_or(authority);
    if let Some(after) = host_port.strip_prefix('[') {
        return after.split(']').next();
    }
    host_port.split(':').next()
}

pub struct V380App {
    pub rt: Arc<Runtime>,
    pub tx: Sender<UiEvent>,
    pub rx: Receiver<UiEvent>,

    pub config: CameraConfig,
    pub cameras: Vec<CameraSlot>,
    pub selected_cam: usize,
    pub discovered: Vec<DiscoveredCamera>,
    pub reuse_active_creds: bool,
    pub ffmpeg_path: Option<String>,
    pub mpv_path: Option<String>,
    pub show_password: bool,
    pub connected: bool,
    pub capabilities: CameraCapabilities,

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
    pub live_child: Option<Arc<Mutex<Option<Child>>>>,
    pub live_frame_slot: Arc<Mutex<Option<egui::ColorImage>>>,
    pub live_session_id: u64,
    pub audio_enabled: bool,
    pub audio_stop_flag: Option<Arc<AtomicBool>>,
    pub audio_child: Option<Arc<Mutex<Option<Child>>>>,
    pub audio_session_id: u64,
    pub video_fullscreen: bool,
    pub show_sidebar: bool,
    pub sidebar_auto_collapsed: bool,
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

        let app_cfg = AppConfig::load();
        let config = app_cfg.primary_camera();
        let cameras: Vec<CameraSlot> = app_cfg
            .cameras
            .iter()
            .cloned()
            .map(CameraSlot::from_config)
            .collect();
        let selected_cam = app_cfg
            .active_camera_id
            .as_ref()
            .and_then(|id| cameras.iter().position(|c| c.id == *id))
            .unwrap_or(0);
        let ffmpeg_path = app_cfg.ffmpeg_path.clone();
        let mpv_path = app_cfg.mpv_path.clone();

        let mut app = Self {
            rt,
            tx,
            rx,
            config,
            cameras,
            selected_cam,
            discovered: Vec::new(),
            reuse_active_creds: false,
            ffmpeg_path,
            mpv_path,
            show_password: false,
            connected: false,
            capabilities: CameraCapabilities::default(),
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
            live_child: None,
            live_frame_slot: Arc::new(Mutex::new(None)),
            live_session_id: 0,
            audio_enabled: false,
            audio_stop_flag: None,
            audio_child: None,
            audio_session_id: 0,
            video_fullscreen: false,
            show_sidebar: true,
            sidebar_auto_collapsed: false,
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
}

