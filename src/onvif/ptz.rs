use anyhow::Result;

use super::xml::{escape_xml, extract_attr, extract_xml_value, find_closing_tag_start};
use super::{ImagingInfo, OnvifClient};

impl OnvifClient {
    pub async fn get_imaging_settings(&self, video_source_token: &str) -> Result<ImagingInfo> {
        let body = format!(
            r#"<GetImagingSettings xmlns="http://www.onvif.org/ver20/imaging/wsdl">
                <VideoSourceToken>{}</VideoSourceToken>
            </GetImagingSettings>"#,
            escape_xml(video_source_token)
        );
        let xml = self.send_soap(&self.imaging_endpoint(), &body).await?;
        Ok(ImagingInfo {
            brightness: extract_xml_value(&xml, "Brightness")
                .and_then(|v| v.parse().ok())
                .unwrap_or(50.0),
            contrast: extract_xml_value(&xml, "Contrast")
                .and_then(|v| v.parse().ok())
                .unwrap_or(50.0),
            ir_cut_filter: extract_xml_value(&xml, "IrCutFilter")
                .unwrap_or_else(|| "AUTO".to_string()),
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
            escape_xml(video_source_token),
            brightness,
            contrast,
            escape_xml(ir_mode)
        );
        self.send_soap(&self.imaging_endpoint(), &body).await?;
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
            escape_xml(profile_token),
            x,
            y
        );
        self.send_soap(&self.ptz_endpoint(), &body).await?;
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
        self.send_soap(&self.ptz_endpoint(), &body).await?;
        Ok(())
    }

    pub async fn ptz_goto_home(&self, profile_token: &str) -> Result<()> {
        let body = format!(
            r#"<GotoHomePosition xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
            </GotoHomePosition>"#,
            escape_xml(profile_token)
        );
        self.send_soap(&self.ptz_endpoint(), &body).await?;
        Ok(())
    }

    pub async fn get_presets(&self, profile_token: &str) -> Result<Vec<(String, String)>> {
        let body = format!(
            r#"<GetPresets xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
            </GetPresets>"#,
            escape_xml(profile_token)
        );
        let xml = self.send_soap(&self.ptz_endpoint(), &body).await?;
        let mut list = Vec::new();
        let mut search_from = 0;
        while let Some(lt_rel) = xml[search_from..].find('<') {
            let lt = search_from + lt_rel;
            let after_lt = &xml[lt + 1..];
            if after_lt.starts_with('/') || after_lt.starts_with('?') || after_lt.starts_with('!') {
                search_from = lt + 1;
                continue;
            }
            let Some(gt_rel) = after_lt.find('>') else {
                break;
            };
            let tag_header = &after_lt[..gt_rel];
            let tag_name_full = tag_header.split_whitespace().next().unwrap_or("");
            let tag_local = tag_name_full
                .rsplit(':')
                .next()
                .unwrap_or(tag_name_full)
                .trim_end_matches('/');
            let content_start = lt + 1 + gt_rel + 1;
            if tag_local == "Preset" {
                if let Some(token) = extract_attr(tag_header, "token") {
                    if tag_header.trim_end().ends_with('/') {
                        list.push((token, "(tanpa nama)".to_string()));
                        search_from = content_start;
                        continue;
                    }
                    let rest = &xml[content_start..];
                    let chunk_end = find_closing_tag_start(rest, "Preset").unwrap_or(rest.len());
                    let name = extract_xml_value(&rest[..chunk_end], "Name")
                        .unwrap_or_else(|| "(tanpa nama)".to_string());
                    list.push((token, name));
                    search_from = content_start + chunk_end;
                    continue;
                }
            }
            search_from = content_start;
        }
        Ok(list)
    }

    pub async fn set_preset(&self, profile_token: &str, name: &str) -> Result<String> {
        let body = format!(
            r#"<SetPreset xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
                <PresetName>{}</PresetName>
            </SetPreset>"#,
            escape_xml(profile_token),
            escape_xml(name)
        );
        let xml = self.send_soap(&self.ptz_endpoint(), &body).await?;
        Ok(extract_xml_value(&xml, "PresetToken").unwrap_or_else(|| "OK".to_string()))
    }

    pub async fn goto_preset(&self, profile_token: &str, preset_token: &str) -> Result<()> {
        let body = format!(
            r#"<GotoPreset xmlns="http://www.onvif.org/ver20/ptz/wsdl">
                <ProfileToken>{}</ProfileToken>
                <PresetToken>{}</PresetToken>
            </GotoPreset>"#,
            escape_xml(profile_token),
            escape_xml(preset_token)
        );
        self.send_soap(&self.ptz_endpoint(), &body).await?;
        Ok(())
    }

}
