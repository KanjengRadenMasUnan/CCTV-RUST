use eframe::egui;

use crate::onvif::{DeviceInfo, ImagingInfo};
use crate::qr_scanner::QrConnectData;

pub enum UiEvent {
    Log(String),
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
