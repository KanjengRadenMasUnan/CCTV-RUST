use anyhow::{Context, Result};
use eframe::egui;
use std::process::Command;
use std::time::{Duration, Instant};
use tokio::time::sleep;

use crate::app::{UiEvent, V380App};
use crate::onvif::ImagingInfo;
use crate::v380_proto::discover_lan;

impl V380App {
    pub fn trigger_connect(&mut self, ctx: &egui::Context) {
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.push_log(format!("Menghubungkan ke {}...", cfg.ip.trim()));

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?;
                let info = onvif.get_device_info().await?;
                let profiles = onvif.get_profiles().await?;

                let active_profile = if !cfg.profile_token.trim().is_empty() {
                    cfg.profile_token.trim().to_string()
                } else {
                    profiles
                        .first()
                        .cloned()
                        .context("Kamera tidak mengembalikan ProfileToken")?
                };

                let video_source = if !cfg.video_source_token.trim().is_empty() {
                    cfg.video_source_token.trim().to_string()
                } else {
                    onvif
                        .get_video_source_token()
                        .await
                        .unwrap_or_else(|_| "V_SRC_000".to_string())
                };

                let stream_uri = onvif.get_stream_uri(&active_profile).await.unwrap_or_default();
                let snapshot_uri = onvif
                    .get_snapshot_uri(&active_profile)
                    .await
                    .unwrap_or_default();
                let imaging = onvif
                    .get_imaging_settings(&video_source)
                    .await
                    .unwrap_or_default();
                let presets = onvif.get_presets(&active_profile).await.unwrap_or_default();

                let _ = tx.send(UiEvent::Connected {
                    info,
                    profiles,
                    video_source,
                    stream_uri,
                    snapshot_uri,
                    imaging,
                    presets,
                });
                Ok(())
            }
            .await;

            if let Err(e) = res {
                let _ = tx.send(UiEvent::Log(format!("Gagal terhubung: {}", e)));
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_discover(&mut self, ctx: &egui::Context) {
        let target_ip = self.config.ip.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.push_log("Memindai jaringan lokal untuk kamera ONVIF/V380...");

        self.rt.spawn(async move {
            match discover_lan(&target_ip).await {
                Ok(items) if items.is_empty() => {
                    let _ = tx.send(UiEvent::Log(
                        "Scan UDP selesai: tidak ada respons UDP baru diterima.".to_string(),
                    ));
                }
                Ok(items) => {
                    for line in items {
                        let _ = tx.send(UiEvent::Log(line));
                    }
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("Error scan LAN: {}", e)));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_snapshot(&mut self, ctx: &egui::Context) {
        if self.snapshot_in_flight || (self.snapshot_uri.is_empty() && self.stream_uri.is_empty()) {
            return;
        }
        let onvif_opt = self.config.make_onvif().ok();
        let snap_uri = self.snapshot_uri.clone();
        let stream_uri = self.stream_uri.clone();
        let user = self.config.username.trim().to_string();
        let pass = self.config.password.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.snapshot_in_flight = true;
        self.last_snapshot_req = Instant::now();

        self.rt.spawn(async move {
            let result: Result<egui::ColorImage> = async {
                let mut fetched_bytes: Option<Vec<u8>> = None;
                let mut last_err = String::new();

                if !snap_uri.is_empty() {
                    if let Some(onvif) = onvif_opt {
                        match onvif.fetch_snapshot_bytes(&snap_uri).await {
                            Ok(b) => fetched_bytes = Some(b),
                            Err(e) => last_err = e.to_string(),
                        }
                    }
                }

                if fetched_bytes.is_none() && !stream_uri.is_empty() {
                    let auth_rtsp = if let Some(rest) = stream_uri.strip_prefix("rtsp://") {
                        if rest.contains('@') {
                            stream_uri
                        } else {
                            format!("rtsp://{}:{}@{}", user, pass, rest)
                        }
                    } else {
                        stream_uri
                    };

                    let ff_res = tokio::time::timeout(
                        Duration::from_secs(6),
                        tokio::task::spawn_blocking(move || {
                            Command::new("ffmpeg")
                                .args([
                                    "-y",
                                    "-loglevel",
                                    "error",
                                    "-rtsp_transport",
                                    "tcp",
                                    "-i",
                                    &auth_rtsp,
                                    "-frames:v",
                                    "1",
                                    "-f",
                                    "image2pipe",
                                    "-vcodec",
                                    "mjpeg",
                                    "-",
                                ])
                                .output()
                        }),
                    )
                    .await;

                    match ff_res {
                        Ok(Ok(Ok(out))) if out.status.success() && !out.stdout.is_empty() => {
                            fetched_bytes = Some(out.stdout);
                        }
                        Ok(Ok(Ok(out))) => {
                            let err_txt = String::from_utf8_lossy(&out.stderr);
                            last_err = format!("{} | RTSP fallback: {}", last_err, err_txt.trim());
                        }
                        Ok(Ok(Err(e))) => {
                            last_err = format!("{} | ffmpeg error: {}", last_err, e);
                        }
                        Ok(Err(e)) => {
                            last_err = format!("{} | task error: {}", last_err, e);
                        }
                        Err(_) => {
                            last_err = format!("{} | RTSP snapshot timeout", last_err);
                        }
                    }
                }

                let bytes = fetched_bytes.with_context(|| last_err)?;
                let dyn_img = image::load_from_memory(&bytes)
                    .context("Format gambar snapshot tidak valid")?;
                let rgba = dyn_img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                Ok(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
            }
            .await;

            match result {
                Ok(img) => {
                    let _ = tx.send(UiEvent::SnapshotFrame(img));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::SnapshotFailed(e.to_string()));
                }
            }
            ctx.request_repaint();
        });
    }


    pub fn trigger_ptz_step(&mut self, ctx: &egui::Context, x: f32, y: f32, label: &'static str) {
        let cfg = self.config.clone();
        let step_ms = self.ptz_step_ms;
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?;
                let profile = if !cfg.profile_token.trim().is_empty() {
                    cfg.profile_token.trim().to_string()
                } else {
                    onvif
                        .get_profiles()
                        .await?
                        .into_iter()
                        .next()
                        .context("ProfileToken kosong")?
                };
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
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?;
                let profile = if !cfg.profile_token.trim().is_empty() {
                    cfg.profile_token.trim().to_string()
                } else {
                    onvif
                        .get_profiles()
                        .await?
                        .into_iter()
                        .next()
                        .context("ProfileToken kosong")?
                };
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
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.new_preset_name.clear();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?;
                let profile = if !cfg.profile_token.trim().is_empty() {
                    cfg.profile_token.trim().to_string()
                } else {
                    onvif
                        .get_profiles()
                        .await?
                        .into_iter()
                        .next()
                        .context("ProfileToken kosong")?
                };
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
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let onvif = cfg.make_onvif()?;
                let profile = if !cfg.profile_token.trim().is_empty() {
                    cfg.profile_token.trim().to_string()
                } else {
                    onvif
                        .get_profiles()
                        .await?
                        .into_iter()
                        .next()
                        .context("ProfileToken kosong")?
                };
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
        let img = self.imaging.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<ImagingInfo> = async {
                let onvif = cfg.make_onvif()?;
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
