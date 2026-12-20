#[derive(Debug, Clone)]
pub struct CameraCapabilities {
    pub has_ptz: bool,
    pub has_imaging: bool,
    pub has_presets: bool,
    pub media_url: String,
    pub imaging_url: String,
    pub ptz_url: String,
    pub time_offset_secs: i64,
}

impl Default for CameraCapabilities {
    fn default() -> Self {
        Self {
            has_ptz: true,
            has_imaging: true,
            has_presets: true,
            media_url: String::new(),
            imaging_url: String::new(),
            ptz_url: String::new(),
            time_offset_secs: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DeviceInfo {
    pub manufacturer: String,
    pub model: String,
    pub firmware: String,
    pub serial_number: String,
    pub hardware_id: String,
}

#[derive(Debug, Clone)]
pub struct ImagingInfo {
    pub brightness: f32,
    pub contrast: f32,
    pub ir_cut_filter: String,
}

impl Default for ImagingInfo {
    fn default() -> Self {
        Self {
            brightness: 50.0,
            contrast: 50.0,
            ir_cut_filter: "AUTO".to_string(),
        }
    }
}

