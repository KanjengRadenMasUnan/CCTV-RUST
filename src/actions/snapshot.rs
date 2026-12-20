use anyhow::{bail, Context, Result};
use eframe::egui;
use std::io::Read;
use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::app::{UiEvent, V380App};
use crate::config::build_auth_rtsp_url;
use crate::media::player::build_command;

impl V380App {
    pub fn trigger_snapshot(&mut self, ctx: &egui::Context) {
        if self.snapshot_in_flight || (self.snapshot_uri.is_empty() && self.stream_uri.is_empty()) {
            return;
        }
        let caps = self.capabilities.clone();
        let onvif_opt = self
            .config
            .make_onvif()
            .ok()
            .map(|c| c.with_capabilities(&caps));
        let snap_uri = self.snapshot_uri.clone();
        let stream_uri = self.stream_uri.clone();
        let user = self.config.username.trim().to_string();
        let pass = self.config.password.clone();
        let transport_arg = self
            .config
            .rtsp_transport
            .ffmpeg_arg()
            .map(|s| s.to_string());
        let ffmpeg_path = self.ffmpeg_path.clone();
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
                    let auth_rtsp = build_auth_rtsp_url(&stream_uri, &user, &pass);

                    let ff_res = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
                        let mut cmd = build_command("ffmpeg", ffmpeg_path.as_deref());
                        cmd.args(["-y", "-loglevel", "error"]);
                        if let Some(t) = &transport_arg {
                            cmd.args(["-rtsp_transport", t]);
                        }
                        let mut child = cmd
                            .args([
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
                            .stdout(Stdio::piped())
                            .stderr(Stdio::piped())
                            .spawn()
                            .context("Gagal menjalankan ffmpeg")?;

                        let mut stdout = child
                            .stdout
                            .take()
                            .context("Gagal membuka stdout ffmpeg")?;
                        let mut stderr = child
                            .stderr
                            .take()
                            .context("Gagal membuka stderr ffmpeg")?;

                        let out_handle = std::thread::spawn(move || {
                            let mut data = Vec::new();
                            let _ = stdout.read_to_end(&mut data);
                            data
                        });
                        let err_handle = std::thread::spawn(move || {
                            let mut data = Vec::new();
                            let _ = stderr.read_to_end(&mut data);
                            data
                        });

                        let deadline = Instant::now() + Duration::from_secs(6);
                        let status = loop {
                            if let Some(st) =
                                child.try_wait().context("Gagal memeriksa status ffmpeg")?
                            {
                                break st;
                            }
                            if Instant::now() >= deadline {
                                let _ = child.kill();
                                let _ = child.wait();
                                let _ = out_handle.join();
                                let _ = err_handle.join();
                                bail!("RTSP snapshot timeout");
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        };

                        let out_bytes = out_handle.join().unwrap_or_default();
                        let err_bytes = err_handle.join().unwrap_or_default();

                        if status.success() && !out_bytes.is_empty() {
                            Ok(out_bytes)
                        } else {
                            let err_txt = String::from_utf8_lossy(&err_bytes);
                            bail!("RTSP fallback: {}", err_txt.trim())
                        }
                    })
                    .await;

                    match ff_res {
                        Ok(Ok(bytes)) => {
                            fetched_bytes = Some(bytes);
                        }
                        Ok(Err(e)) => {
                            last_err = format!("{} | {}", last_err, e);
                        }
                        Err(e) => {
                            last_err = format!("{} | task error: {}", last_err, e);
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

}
