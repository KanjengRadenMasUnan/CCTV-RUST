use serde::{Deserialize, Serialize};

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
    pub onvif_path: String,
    pub binary_port: String,
    pub username: String,
    pub password: String,
    pub device_id: String,
    pub serial_number: String,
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

