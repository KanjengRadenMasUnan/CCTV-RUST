use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::Utc;
use rand::RngCore;
use reqwest::Client;
use sha1::{Digest, Sha1};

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

fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn extract_xml_value<'a>(xml: &'a str, local_name: &str) -> Option<&'a str> {
    let mut search_from = 0;
    while let Some(lt_rel) = xml[search_from..].find('<') {
        let lt = search_from + lt_rel;
        let after_lt = &xml[lt + 1..];
        if after_lt.starts_with('/') || after_lt.starts_with('?') || after_lt.starts_with('!') {
            search_from = lt + 1;
            continue;
        }
        let gt_rel = after_lt.find('>')?;
        let tag_header = &after_lt[..gt_rel];
        let tag_name_full = tag_header.split_whitespace().next().unwrap_or("");
        let tag_local = tag_name_full
            .rsplit(':')
            .next()
            .unwrap_or(tag_name_full)
            .trim_end_matches('/');
        if tag_local == local_name && !tag_header.trim_end().ends_with('/') {
            let content_start = lt + 1 + gt_rel + 1;
            let rest = &xml[content_start..];
            let end_idx = rest.find("</")?;
            return Some(rest[..end_idx].trim());
        }
        search_from = lt + 1 + gt_rel + 1;
    }
    None
}

fn extract_attr<'a>(tag: &'a str, attr_name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let needle = format!("{}={}", attr_name, quote);
        if let Some(idx) = tag.find(&needle) {
            let after = &tag[idx + needle.len()..];
            if let Some(end) = after.find(quote) {
                return Some(&after[..end]);
            }
        }
    }
    None
}

#[derive(Clone)]
pub struct OnvifClient {
    http: Client,
    base_url: String,
    username: String,
    password: String,
}

impl OnvifClient {
    pub fn new(ip: &str, port: u16, username: &str, password: &str) -> Self {
        Self {
            http: Client::builder()
                .timeout(std::time::Duration::from_secs(6))
                .build()
                .unwrap_or_else(|_| Client::new()),
            base_url: format!("http://{}:{}", ip.trim(), port),
            username: username.to_string(),
            password: password.to_string(),
        }
    }

    fn build_security_header(&self) -> String {
        let mut nonce = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut nonce);
        let created = Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

        let mut hasher = Sha1::new();
        hasher.update(nonce);
        hasher.update(created.as_bytes());
        hasher.update(self.password.as_bytes());
        let digest = BASE64.encode(hasher.finalize());
        let nonce_b64 = BASE64.encode(nonce);

        format!(
            r#"<s:Header>
                <Security s:mustUnderstand="1" xmlns="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd">
                    <UsernameToken>
                        <Username>{}</Username>
                        <Password Type="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-username-token-profile-1.0#PasswordDigest">{}</Password>
                        <Nonce EncodingType="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-soap-message-security-1.0#Base64Binary">{}</Nonce>
                        <Created xmlns="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd">{}</Created>
                    </UsernameToken>
                </Security>
            </s:Header>"#,
            escape_xml(&self.username), digest, nonce_b64, created
        )
    }

    async fn send_soap(&self, path: &str, body_xml: &str) -> Result<String> {
        let envelope = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
            <s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope">
                {}
                <s:Body>{}</s:Body>
            </s:Envelope>"#,
            self.build_security_header(),
            body_xml
        );

        let url = format!("{}{}", self.base_url, path);
        let resp = self
            .http
            .post(&url)
            .header("Content-Type", "application/soap+xml; charset=utf-8")
            .body(envelope)
            .send()
            .await
            .context("Gagal mengirim request ONVIF")?;

        let status = resp.status();
        let text = resp.text().await?;
        if !status.is_success() {
            bail!("ONVIF Error ({}): {}", status, text);
        }
        Ok(text)
    }

    pub async fn get_device_info(&self) -> Result<DeviceInfo> {
        let body = r#"<GetDeviceInformation xmlns="http://www.onvif.org/ver10/device/wsdl"/>"#;
        let xml = self.send_soap("/onvif/device_service", body).await?;

        Ok(DeviceInfo {
            manufacturer: extract_xml_value(&xml, "Manufacturer")
                .unwrap_or("-")
                .to_string(),
            model: extract_xml_value(&xml, "Model").unwrap_or("-").to_string(),
            firmware: extract_xml_value(&xml, "FirmwareVersion")
                .unwrap_or("-")
                .to_string(),
            serial_number: extract_xml_value(&xml, "SerialNumber")
                .unwrap_or("-")
                .to_string(),
            hardware_id: extract_xml_value(&xml, "HardwareId")
                .unwrap_or("-")
                .to_string(),
        })
    }

    pub async fn get_profiles(&self) -> Result<Vec<String>> {
        let body = r#"<GetProfiles xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#;
        let xml = self.send_soap("/onvif/media_service", body).await?;

        let mut tokens = Vec::new();
        let mut search_from = 0;

        while let Some(pos) = xml[search_from..].find("Profiles") {
            let abs_pos = search_from + pos;
            let tag_slice = &xml[abs_pos..];
            if let Some(tag_end) = tag_slice.find('>') {
                let opening_tag = &tag_slice[..tag_end];
                if let Some(tok_idx) = opening_tag.find("token=\"") {
                    let after_quote = &opening_tag[tok_idx + 7..];
                    if let Some(end_quote) = after_quote.find('"') {
                        let token = after_quote[..end_quote].to_string();
                        if !tokens.contains(&token) {
                            tokens.push(token);
                        }
                    }
                }
                search_from = abs_pos + tag_end + 1;
            } else {
                break;
            }
        }

        if tokens.is_empty() {
            bail!("Tidak ditemukan ProfileToken dalam respons XML");
        }

        Ok(tokens)
    }

    pub async fn get_video_source_token(&self) -> Result<String> {
        let body = r#"<GetProfiles xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#;
        let xml = self.send_soap("/onvif/media_service", body).await?;

        if let Some(src_tok) = extract_xml_value(&xml, "SourceToken") {
            return Ok(src_tok.to_string());
        }

        let vs_body = r#"<GetVideoSources xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#;
        let vs_xml = self.send_soap("/onvif/media_service", vs_body).await?;
        if let Some(tok_idx) = vs_xml.find("token=\"") {
            let after = &vs_xml[tok_idx + 7..];
            if let Some(end_q) = after.find('"') {
                return Ok(after[..end_q].to_string());
            }
        }

        bail!("VideoSourceToken tidak ditemukan")
    }

    pub async fn get_stream_uri(&self, profile_token: &str) -> Result<String> {
        let body = format!(
            r#"<GetStreamUri xmlns="http://www.onvif.org/ver10/media/wsdl">
                <StreamSetup>
                    <Stream xmlns="http://www.onvif.org/ver10/schema">RTP-Unicast</Stream>
                    <Transport xmlns="http://www.onvif.org/ver10/schema">
                        <Protocol>RTSP</Protocol>
                    </Transport>
                </StreamSetup>
                <ProfileToken>{}</ProfileToken>
            </GetStreamUri>"#,
            escape_xml(profile_token)
        );
        let xml = self.send_soap("/onvif/media_service", &body).await?;
        extract_xml_value(&xml, "Uri")
            .map(|s| s.to_string())
            .context("Tag Uri tidak ditemukan")
    }

    pub async fn get_snapshot_uri(&self, profile_token: &str) -> Result<String> {
        let body = format!(
            r#"<GetSnapshotUri xmlns="http://www.onvif.org/ver10/media/wsdl">
                <ProfileToken>{}</ProfileToken>
            </GetSnapshotUri>"#,
            escape_xml(profile_token)
        );
        let xml = self.send_soap("/onvif/media_service", &body).await?;
        extract_xml_value(&xml, "Uri")
            .map(|s| s.to_string())
            .context("Snapshot Uri tidak ditemukan")
    }

    pub async fn fetch_snapshot_bytes(&self, snapshot_url: &str) -> Result<Vec<u8>> {
        let resp = self.http.get(snapshot_url).send().await?;
        if resp.status().is_success() {
            return Ok(resp.bytes().await?.to_vec());
        }
        let auth_resp = self
            .http
            .get(snapshot_url)
            .basic_auth(&self.username, Some(&self.password))
            .send()
            .await?;
        if !auth_resp.status().is_success() {
            bail!("Gagal mengambil snapshot HTTP ({})", auth_resp.status());
        }
        Ok(auth_resp.bytes().await?.to_vec())
    }

    pub async fn get_imaging_settings(&self, video_source_token: &str) -> Result<ImagingInfo> {
        let body = format!(
            r#"<GetImagingSettings xmlns="http://www.onvif.org/ver20/imaging/wsdl">
                <VideoSourceToken>{}</VideoSourceToken>
            </GetImagingSettings>"#,
            escape_xml(video_source_token)
        );
        let xml = self.send_soap("/onvif/image_service", &body).await?;
        Ok(ImagingInfo {
            brightness: extract_xml_value(&xml, "Brightness")
                .and_then(|v| v.parse().ok())
                .unwrap_or(50.0),
            contrast: extract_xml_value(&xml, "Contrast")
                .and_then(|v| v.parse().ok())
                .unwrap_or(50.0),
            ir_cut_filter: extract_xml_value(&xml, "IrCutFilter")
                .unwrap_or("AUTO")
                .to_string(),
        })
    }

    pub async fn set_imaging_all(
        &self,
        video_source_token: &str,
        brightness: f32,
        contrast: f32,
        ir_mode: &str,
    ) -> Result<()> {
        let body = format!(
            r#"<SetImagingSettings xmlns="http://www.onvif.org/ver20/imaging/wsdl">
                <VideoSourceToken>{}</VideoSourceToken>
                <ImagingSettings>
                    <Brightness xmlns="http://www.onvif.org/ver10/schema">{:.1}</Brightness>
                    <Contrast xmlns="http://www.onvif.org/ver10/schema">{:.1}</Contrast>
                    <IrCutFilter xmlns="http://www.onvif.org/ver10/schema">{}</IrCutFilter>
                </ImagingSettings>
            </SetImagingSettings>"#,
            escape_xml(video_source_token), brightness, contrast, escape_xml(ir_mode)
        );
        self.send_soap("/onvif/image_service", &body).await?;
        Ok(())
    }

    pub async fn ptz_continuous_move(&self, profile_token: &str, x: f32, y: f32) -> Result<()> {
        let body = format!(
            r#"<ContinuousMove xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
                <Velocity>
                    <PanTilt x="{:.2}" y="{:.2}" xmlns="http://www.onvif.org/ver10/schema"/>
                </Velocity>
            </ContinuousMove>"#,
            escape_xml(profile_token), x, y
        );
        self.send_soap("/onvif/ptz_service", &body).await?;
        Ok(())
    }

    pub async fn ptz_stop(&self, profile_token: &str) -> Result<()> {
        let body = format!(
            r#"<Stop xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
                <PanTilt>true</PanTilt>
                <Zoom>true</Zoom>
            </Stop>"#,
            escape_xml(profile_token)
        );
        self.send_soap("/onvif/ptz_service", &body).await?;
        Ok(())
    }

    pub async fn ptz_goto_home(&self, profile_token: &str) -> Result<()> {
        let body = format!(
            r#"<GotoHomePosition xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
            </GotoHomePosition>"#,
            escape_xml(profile_token)
        );
        self.send_soap("/onvif/ptz_service", &body).await?;
        Ok(())
    }

    pub async fn get_presets(&self, profile_token: &str) -> Result<Vec<(String, String)>> {
        let body = format!(
            r#"<GetPresets xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
            </GetPresets>"#,
            escape_xml(profile_token)
        );
        let xml = self.send_soap("/onvif/ptz_service", &body).await?;
        let mut list = Vec::new();
        let mut search_from = 0;
        while let Some(rel) = xml[search_from..].find("Preset") {
            let pos = search_from + rel;
            let rest = &xml[pos..];
            if let Some(gt) = rest.find('>') {
                let tag = &rest[..gt];
                if let Some(token) = extract_attr(tag, "token") {
                    let after_tag = &rest[gt + 1..];
                    let chunk_end = after_tag.find("Preset>").unwrap_or(after_tag.len());
                    let name = extract_xml_value(&after_tag[..chunk_end], "Name")
                        .unwrap_or("(tanpa nama)")
                        .to_string();
                    list.push((token.to_string(), name));
                }
                search_from = pos + gt + 1;
            } else {
                break;
            }
        }
        Ok(list)
    }

    pub async fn set_preset(&self, profile_token: &str, name: &str) -> Result<String> {
        let body = format!(
            r#"<SetPreset xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
                <PresetName>{}</PresetName>
            </SetPreset>"#,
            escape_xml(profile_token), escape_xml(name)
        );
        let xml = self.send_soap("/onvif/ptz_service", &body).await?;
        Ok(extract_xml_value(&xml, "PresetToken")
            .unwrap_or("OK")
            .to_string())
    }

    pub async fn goto_preset(&self, profile_token: &str, preset_token: &str) -> Result<()> {
        let body = format!(
            r#"<GotoPreset xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
                <PresetToken>{}</PresetToken>
            </GotoPreset>"#,
            escape_xml(profile_token), escape_xml(preset_token)
        );
        self.send_soap("/onvif/ptz_service", &body).await?;
        Ok(())
    }

    pub async fn reboot(&self) -> Result<String> {
        let body = r#"<SystemReboot xmlns="http://www.onvif.org/ver10/device/wsdl"/>"#;
        self.send_soap("/onvif/device_service", body).await
    }

    pub async fn factory_reset(&self, hard: bool) -> Result<String> {
        let mode = if hard { "Hard" } else { "Soft" };
        let body = format!(
            r#"<SetSystemFactoryDefault xmlns="http://www.onvif.org/ver10/device/wsdl">
                <FactoryDefault>{}</FactoryDefault>
            </SetSystemFactoryDefault>"#,
            mode
        );
        self.send_soap("/onvif/device_service", &body).await
    }
}
