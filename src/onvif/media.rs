use anyhow::{bail, Context, Result};
use reqwest::header::{AUTHORIZATION, WWW_AUTHENTICATE};
use reqwest::StatusCode;

use super::digest::build_digest_header;
use super::xml::{escape_xml, extract_attr, extract_opening_tags, extract_xml_value};
use super::OnvifClient;

impl OnvifClient {
    pub async fn get_profiles(&self) -> Result<Vec<String>> {
        let body = r#"<GetProfiles xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#;
        let xml = self.send_soap(&self.media_endpoint(), body).await?;

        let mut tokens = Vec::new();
        for tag in extract_opening_tags(&xml, "Profiles") {
            if let Some(token) = extract_attr(tag, "token") {
                if !tokens.contains(&token) {
                    tokens.push(token);
                }
            }
        }

        if tokens.is_empty() {
            bail!("Tidak ditemukan ProfileToken dalam respons XML");
        }

        Ok(tokens)
    }

    pub async fn get_video_source_token(&self) -> Result<String> {
        let body = r#"<GetProfiles xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#;
        let xml = self.send_soap(&self.media_endpoint(), body).await?;

        if let Some(src_tok) = extract_xml_value(&xml, "SourceToken") {
            return Ok(src_tok);
        }

        let vs_body = r#"<GetVideoSources xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#;
        let vs_xml = self.send_soap(&self.media_endpoint(), vs_body).await?;
        for tag in extract_opening_tags(&vs_xml, "VideoSources") {
            if let Some(token) = extract_attr(tag, "token") {
                return Ok(token);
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
        let xml = self.send_soap(&self.media_endpoint(), &body).await?;
        extract_xml_value(&xml, "Uri").context("Tag Uri tidak ditemukan")
    }

    pub async fn get_snapshot_uri(&self, profile_token: &str) -> Result<String> {
        let body = format!(
            r#"<GetSnapshotUri xmlns="http://www.onvif.org/ver10/media/wsdl">
                <ProfileToken>{}</ProfileToken>
            </GetSnapshotUri>"#,
            escape_xml(profile_token)
        );
        let xml = self.send_soap(&self.media_endpoint(), &body).await?;
        extract_xml_value(&xml, "Uri").context("Snapshot Uri tidak ditemukan")
    }

    pub async fn fetch_snapshot_bytes(&self, snapshot_url: &str) -> Result<Vec<u8>> {
        let resp = self.http.get(snapshot_url).send().await?;
        let status = resp.status();
        if status.is_success() {
            return Ok(resp.bytes().await?.to_vec());
        }

        if status == StatusCode::UNAUTHORIZED {
            let final_url = resp.url().clone();
            let req_uri = match final_url.query() {
                Some(q) => format!("{}?{}", final_url.path(), q),
                None => final_url.path().to_string(),
            };
            let digest_challenge = resp
                .headers()
                .get_all(WWW_AUTHENTICATE)
                .iter()
                .filter_map(|v| v.to_str().ok())
                .find(|s| {
                    let t = s.trim_start();
                    t.len() >= 7 && t[..7].eq_ignore_ascii_case("digest ")
                })
                .map(|s| s.to_string());

            if let Some(challenge) = digest_challenge {
                if let Some(auth_val) = build_digest_header(
                    &challenge,
                    "GET",
                    &req_uri,
                    &self.username,
                    &self.password,
                ) {
                    let digest_resp = self
                        .http
                        .get(final_url)
                        .header(AUTHORIZATION, auth_val)
                        .send()
                        .await?;
                    if digest_resp.status().is_success() {
                        return Ok(digest_resp.bytes().await?.to_vec());
                    }
                    bail!("Gagal mengambil snapshot Digest HTTP ({})", digest_resp.status());
                }
            }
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

}
