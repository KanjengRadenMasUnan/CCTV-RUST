use eframe::egui;

use crate::discovery::DiscoveredCamera;
use crate::onvif::{CameraCapabilities, DeviceInfo, ImagingInfo};
use crate::qr_scanner::QrConnectData;

pub enum UiEvent {
    Log(String),
    Discovered(Vec<DiscoveredCamera>),
    QrAutoProvisioned {
        qr: QrConnectData,
        found_ip: Option<String>,
    },
    Connected {
        info: DeviceInfo,
        profiles: Vec<String>,
        video_source: String,
        stream_uri: String,
        snapshot_uri: String,
        imaging: ImagingInfo,
        presets: Vec<(String, String)>,
        capabilities: CameraCapabilities,
        resolved_endpoint: Option<(String, String, String)>,
    },
    ImagingUpdated(ImagingInfo),
    PresetsUpdated(Vec<(String, String)>),
    SnapshotFrame(egui::ColorImage),
    SnapshotFailed(String),
    LiveStreamStopped {
        session_id: u64,
        message: String,
    },
    AudioStopped {
        session_id: u64,
        message: String,
    },
}
