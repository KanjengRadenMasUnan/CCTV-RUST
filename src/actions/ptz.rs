use anyhow::{Context, Result};
use eframe::egui;
use std::time::Duration;
use tokio::time::sleep;

use crate::app::{UiEvent, V380App};
use crate::onvif::{ImagingInfo, OnvifClient};

async fn resolve_profile_token(onvif: &OnvifClient, configured: &str) -> Result<String> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        return Ok(trimmed.to_string());
    }
    onvif
        .get_profiles()
        .await?
        .into_iter()
        .next()
        .context("ProfileToken kosong")
}


impl V380App {
    pub fn trigger_ptz_step(&mut self, ctx: &egui::Context, x: f32, y: f32, label: &'static str) {
        let cfg = self.config.clone();
        let caps = self.capabilities.clone();
        let step_ms = self.ptz_step_ms;
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?.with_capabilities(&caps);
                let profile = resolve_profile_token(&onvif, &cfg.profile_token).await?;
                onvif.ptz_continuous_move(&profile, x, y).await?;
                sleep(Duration::from_millis(step_ms)).await;
                onvif.ptz_stop(&profile).await?;
                Ok(())
            }
            .await;

            match res {
                Ok(()) => {
                    let _ = tx.send(UiEvent::Log(format!("PTZ {} selesai.", label)));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("PTZ {} gagal: {}", label, e)));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_ptz_command(&mut self, ctx: &egui::Context, action: &'static str) {
        let cfg = self.config.clone();
        let caps = self.capabilities.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?.with_capabilities(&caps);
                let profile = resolve_profile_token(&onvif, &cfg.profile_token).await?;
                match action {
                    "stop" => onvif.ptz_stop(&profile).await?,
                    "home" => onvif.ptz_goto_home(&profile).await?,
                    _ => {}
                }
                Ok(())
            }
            .await;

            match res {
                Ok(()) => {
                    let _ = tx.send(UiEvent::Log(format!("Perintah PTZ '{}' berhasil.", action)));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("PTZ '{}' gagal: {}", action, e)));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_preset_set(&mut self, ctx: &egui::Context) {
        let name = self.new_preset_name.trim().to_string();
        if name.is_empty() {
            self.push_log("Isi nama preset terlebih dahulu.");
            return;
        }
        let cfg = self.config.clone();
        let caps = self.capabilities.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.new_preset_name.clear();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?.with_capabilities(&caps);
                let profile = resolve_profile_token(&onvif, &cfg.profile_token).await?;
                let tok = onvif.set_preset(&profile, &name).await?;
                let presets = onvif.get_presets(&profile).await.unwrap_or_default();
                let _ = tx.send(UiEvent::Log(format!(
                    "Preset '{}' disimpan (token: {}).",
                    name, tok
                )));
                let _ = tx.send(UiEvent::PresetsUpdated(presets));
                Ok(())
            }
            .await;

            if let Err(e) = res {
                let _ = tx.send(UiEvent::Log(format!("Gagal menyimpan preset: {}", e)));
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_preset_goto(&mut self, ctx: &egui::Context, preset_token: String) {
        let cfg = self.config.clone();
        let caps = self.capabilities.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?.with_capabilities(&caps);
                let profile = resolve_profile_token(&onvif, &cfg.profile_token).await?;
                onvif.goto_preset(&profile, &preset_token).await?;
                Ok(())
            }
            .await;

            match res {
                Ok(()) => {
                    let _ = tx.send(UiEvent::Log(format!(
                        "Kamera bergerak ke preset token: {}",
                        preset_token
                    )));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("Gagal ke preset: {}", e)));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_apply_imaging(&mut self, ctx: &egui::Context) {
        let cfg = self.config.clone();
        let caps = self.capabilities.clone();
        let img = self.imaging.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<ImagingInfo> = async {
                let onvif = cfg.make_onvif()?.with_capabilities(&caps);
                let vsrc = if !cfg.video_source_token.trim().is_empty() {
                    cfg.video_source_token.trim().to_string()
                } else {
                    onvif.get_video_source_token().await?
                };
                onvif
                    .set_imaging_all(&vsrc, img.brightness, img.contrast, &img.ir_cut_filter)
                    .await?;
                onvif.get_imaging_settings(&vsrc).await
            }
            .await;

            match res {
                Ok(updated) => {
                    let _ = tx.send(UiEvent::Log("Pengaturan gambar & IR diperbarui.".to_string()));
                    let _ = tx.send(UiEvent::ImagingUpdated(updated));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("Gagal mengubah gambar: {}", e)));
                }
            }
            ctx.request_repaint();
        });
    }
}
