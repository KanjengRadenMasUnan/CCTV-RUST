mod device;
mod digest;
mod media;
mod ptz;
mod types;
mod xml;

pub use types::{CameraCapabilities, DeviceInfo, ImagingInfo};

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::{Duration, Utc};
use rand::RngCore;
use reqwest::Client;
use sha1::{Digest, Sha1};

use xml::escape_xml;



pub struct OnvifClient {
    http: Client,
    base_url: String,
    device_url: String,
    username: String,
    password: String,
    pub capabilities: CameraCapabilities,
}

impl OnvifClient {
    pub fn new_with_path(
        ip: &str,
        port: u16,
        device_path: &str,
        username: &str,
        password: &str,
    ) -> Self {
        let base_url = format!("http://{}:{}", ip.trim(), port);
        let path_norm = if device_path.trim().is_empty() {
            "/onvif/device_service".to_string()
        } else if device_path.trim().starts_with('/') {
            device_path.trim().to_string()
        } else {
            format!("/{}", device_path.trim())
        };
        Self {
            http: Client::builder()
                .timeout(std::time::Duration::from_secs(6))
                .build()
                .unwrap_or_else(|_| Client::new()),
            device_url: format!("{}{}", base_url, path_norm),
            base_url,
            username: username.to_string(),
            password: password.to_string(),
            capabilities: CameraCapabilities::default(),
        }
    }

    pub fn with_capabilities(mut self, caps: &CameraCapabilities) -> Self {
        self.capabilities = caps.clone();
        self
    }

    fn media_endpoint(&self) -> String {
        if !self.capabilities.media_url.is_empty() {
            self.capabilities.media_url.clone()
        } else {
            format!("{}/onvif/media_service", self.base_url)
        }
    }

    fn imaging_endpoint(&self) -> String {
        if !self.capabilities.imaging_url.is_empty() {
            self.capabilities.imaging_url.clone()
        } else {
            format!("{}/onvif/image_service", self.base_url)
        }
    }

    fn ptz_endpoint(&self) -> String {
        if !self.capabilities.ptz_url.is_empty() {
            self.capabilities.ptz_url.clone()
        } else {
            format!("{}/onvif/ptz_service", self.base_url)
        }
    }

    fn build_security_header(&self) -> String {
        let mut nonce = [0u8; 16];
        rand::thread_rng().fill_bytes(&mut nonce);
        let adjusted = Utc::now() + Duration::seconds(self.capabilities.time_offset_secs);
        let created = adjusted.format("%Y-%m-%dT%H:%M:%SZ").to_string();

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
            escape_xml(&self.username),
            digest,
            nonce_b64,
            created
        )
    }

    async fn send_soap_raw(&self, url: &str, body_xml: &str, with_auth: bool) -> Result<String> {
        let header = if with_auth {
            self.build_security_header()
        } else {
            String::new()
        };
        let envelope = format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
            <s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope">
                {}
                <s:Body>{}</s:Body>
            </s:Envelope>"#,
            header, body_xml
        );

        let resp = self
            .http
            .post(url)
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

    async fn send_soap(&self, url: &str, body_xml: &str) -> Result<String> {
        self.send_soap_raw(url, body_xml, true).await
    }

}
