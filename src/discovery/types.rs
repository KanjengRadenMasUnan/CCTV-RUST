#[derive(Debug, Clone)]
pub struct DiscoveredCamera {
    pub ip: String,
    pub onvif_port: Option<u16>,
    pub binary_port: Option<u16>,
    pub rtsp_port: Option<u16>,
    pub onvif_path: String,
    pub xaddrs: String,
    pub source: String,
}

impl DiscoveredCamera {
    pub fn summary_badges(&self) -> String {
        let mut parts = Vec::new();
        if let Some(p) = self.onvif_port {
            parts.push(format!("ONVIF:{}", p));
        }
        if let Some(p) = self.binary_port {
            parts.push(format!("V380:{}", p));
        }
        if let Some(p) = self.rtsp_port {
            parts.push(format!("RTSP:{}", p));
        }
        if parts.is_empty() {
            self.source.clone()
        } else {
            parts.join(" · ")
        }
    }
}
