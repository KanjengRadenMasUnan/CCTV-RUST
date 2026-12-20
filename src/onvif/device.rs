use anyhow::Result;
use chrono::{NaiveDate, Utc};

use super::xml::{extract_blocks, extract_xml_value, valid_http_url};
use super::{DeviceInfo, OnvifClient};

impl OnvifClient {
    pub async fn sync_time_offset(&mut self) {
        let body = r#"<GetSystemDateAndTime xmlns="http://www.onvif.org/ver10/device/wsdl"/>"#;
        let Ok(xml) = self.send_soap_raw(&self.device_url, body, false).await else {
            return;
        };
        let Some(utc_block) = extract_blocks(&xml, "UTCDateTime").into_iter().next() else {
            return;
        };
        let Some(year) = extract_xml_value(utc_block, "Year").and_then(|v| v.parse::<i32>().ok())
        else {
            return;
        };
        let Some(month) = extract_xml_value(utc_block, "Month").and_then(|v| v.parse::<u32>().ok())
        else {
            return;
        };
        let Some(day) = extract_xml_value(utc_block, "Day").and_then(|v| v.parse::<u32>().ok())
        else {
            return;
        };
        let Some(hour) = extract_xml_value(utc_block, "Hour").and_then(|v| v.parse::<u32>().ok())
        else {
            return;
        };
        let Some(minute) =
            extract_xml_value(utc_block, "Minute").and_then(|v| v.parse::<u32>().ok())
        else {
            return;
        };
        let Some(second) =
            extract_xml_value(utc_block, "Second").and_then(|v| v.parse::<u32>().ok())
        else {
            return;
        };
        if let Some(cam_dt) = NaiveDate::from_ymd_opt(year, month, day)
            .and_then(|d| d.and_hms_opt(hour, minute, second))
        {
            self.capabilities.time_offset_secs = cam_dt.and_utc().timestamp() - Utc::now().timestamp();
        }
    }

    pub async fn resolve_services(&mut self) {
        let mut caps_loaded = false;
        let mut saw_media = false;
        let mut saw_imaging = false;
        let mut saw_ptz = false;

        let cap_body = r#"<GetCapabilities xmlns="http://www.onvif.org/ver10/device/wsdl">
            <Category>All</Category>
        </GetCapabilities>"#;
        if let Ok(xml) = self.send_soap(&self.device_url, cap_body).await {
            caps_loaded = true;
            if let Some(block) = extract_blocks(&xml, "Media").into_iter().next() {
                if let Some(u) = extract_xml_value(block, "XAddr").and_then(|v| valid_http_url(&v))
                {
                    self.capabilities.media_url = u;
                    saw_media = true;
                }
            }
            if let Some(block) = extract_blocks(&xml, "Imaging").into_iter().next() {
                if let Some(u) = extract_xml_value(block, "XAddr").and_then(|v| valid_http_url(&v))
                {
                    self.capabilities.imaging_url = u;
                    saw_imaging = true;
                }
            }
            if let Some(block) = extract_blocks(&xml, "PTZ").into_iter().next() {
                if let Some(u) = extract_xml_value(block, "XAddr").and_then(|v| valid_http_url(&v))
                {
                    self.capabilities.ptz_url = u;
                    saw_ptz = true;
                }
            }
        }

        if !saw_media || !saw_imaging || !saw_ptz {
            let svc_body = r#"<GetServices xmlns="http://www.onvif.org/ver10/device/wsdl">
                <IncludeCapability>false</IncludeCapability>
            </GetServices>"#;
            if let Ok(xml) = self.send_soap(&self.device_url, svc_body).await {
                caps_loaded = true;
                for block in extract_blocks(&xml, "Service") {
                    let ns = extract_xml_value(block, "Namespace").unwrap_or_default();
                    let Some(u) =
                        extract_xml_value(block, "XAddr").and_then(|v| valid_http_url(&v))
                    else {
                        continue;
                    };
                    if !saw_media && ns.contains("ver10/media/wsdl") {
                        self.capabilities.media_url = u;
                        saw_media = true;
                    } else if !saw_imaging && ns.contains("ver20/imaging/wsdl") {
                        self.capabilities.imaging_url = u;
                        saw_imaging = true;
                    } else if !saw_ptz && ns.contains("ver20/ptz/wsdl") {
                        self.capabilities.ptz_url = u;
                        saw_ptz = true;
                    }
                }
            }
        }

        if caps_loaded {
            self.capabilities.has_imaging = saw_imaging;
            self.capabilities.has_ptz = saw_ptz;
            self.capabilities.has_presets = saw_ptz;
        }
    }

    pub async fn get_device_info(&self) -> Result<DeviceInfo> {
        let body = r#"<GetDeviceInformation xmlns="http://www.onvif.org/ver10/device/wsdl"/>"#;
        let xml = self.send_soap(&self.device_url, body).await?;

        Ok(DeviceInfo {
            manufacturer: extract_xml_value(&xml, "Manufacturer")
                .unwrap_or_else(|| "-".to_string()),
            model: extract_xml_value(&xml, "Model").unwrap_or_else(|| "-".to_string()),
            firmware: extract_xml_value(&xml, "FirmwareVersion")
                .unwrap_or_else(|| "-".to_string()),
            serial_number: extract_xml_value(&xml, "SerialNumber")
                .unwrap_or_else(|| "-".to_string()),
            hardware_id: extract_xml_value(&xml, "HardwareId").unwrap_or_else(|| "-".to_string()),
        })
    }


    pub async fn reboot(&self) -> Result<String> {
        let body = r#"<SystemReboot xmlns="http://www.onvif.org/ver10/device/wsdl"/>"#;
        self.send_soap(&self.device_url, body).await
    }

    pub async fn factory_reset(&self, hard: bool) -> Result<String> {
        let mode = if hard { "Hard" } else { "Soft" };
        let body = format!(
            r#"<SetSystemFactoryDefault xmlns="http://www.onvif.org/ver10/device/wsdl">
                <FactoryDefault>{}</FactoryDefault>
            </SetSystemFactoryDefault>"#,
            mode
        );
        self.send_soap(&self.device_url, &body).await
    }
}
