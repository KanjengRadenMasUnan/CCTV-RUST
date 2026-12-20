use anyhow::{bail, Result};
use eframe::egui;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::app::{UiEvent, V380App};
use crate::v380_proto::V380BinaryClient;

impl V380App {
    pub fn trigger_stream_mpv(&mut self, ctx: &egui::Context, substream: bool) {
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.push_log(format!(
            "Membuka stream video {} lewat mpv...",
            if substream { "SD" } else { "HD" }
        ));

        self.rt.spawn(async move {
            let res: Result<()> = async {
                let ip = cfg.ip.trim();
                if ip.is_empty() {
                    bail!("IP Kamera wajib diisi");
                }
                let bin_port = cfg.parsed_binary_port()?;
                let dev_id = cfg.parsed_device_id()?;
                let mut client = V380BinaryClient::connect(ip, bin_port).await?;
                let session = match client
                    .login(ip, bin_port, dev_id, cfg.username.trim(), &cfg.password)
                    .await?
                {
                    Ok(s) => s,
                    Err((cmd, code)) => bail!(
                        "Login media gagal (CMD: 0x{:04X}, Status: 0x{:04X})",
                        cmd,
                        code
                    ),
                };
                V380BinaryClient::stream_video_to_mpv(ip, &session, substream).await
            }
            .await;

            if let Err(e) = res {
                let _ = tx.send(UiEvent::Log(format!("Stream video berhenti: {}", e)));
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_rtsp_mpv(&mut self) {
        if self.stream_uri.is_empty() {
            self.push_log("Stream URI ONVIF belum tersedia. Klik 'Hubungkan' terlebih dahulu.");
            return;
        }
        let user = self.config.username.trim();
        let pass = &self.config.password;
        let auth_uri = if let Some(rest) = self.stream_uri.strip_prefix("rtsp://") {
            format!("rtsp://{}:{}@{}", user, pass, rest)
        } else {
            self.stream_uri.clone()
        };

        match Command::new("mpv")
            .args(["--no-cache", "--profile=low-latency", &auth_uri])
            .spawn()
        {
            Ok(_) => self.push_log(format!("Menjalankan mpv untuk {}", self.stream_uri)),
            Err(e) => self.push_log(format!("Gagal menjalankan mpv: {}", e)),
        }
    }

        pub fn build_auth_rtsp_uri(&self) -> String {
        let user = self.config.username.trim();
        let pass = &self.config.password;
        if let Some(rest) = self.stream_uri.strip_prefix("rtsp://") {
            if rest.contains('@') {
                self.stream_uri.clone()
            } else {
                format!("rtsp://{}:{}@{}", user, pass, rest)
            }
        } else {
            self.stream_uri.clone()
        }
    }

    pub fn stop_live_preview(&mut self) {
        if let Some(flag) = self.live_stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.live_streaming = false;
    }

    pub fn start_live_preview(&mut self, ctx: &egui::Context) {
        self.stop_live_preview();
        self.auto_snapshot = false;

        if self.stream_uri.is_empty() {
            self.push_log("Stream RTSP belum tersedia. Klik 'Hubungkan & Sinkronkan' terlebih dahulu.");
            return;
        }

        let auth_rtsp = self.build_auth_rtsp_uri();
        let stop_flag = Arc::new(AtomicBool::new(false));
        self.live_stop_flag = Some(stop_flag.clone());
        self.live_streaming = true;
        self.push_log("Memulai live video preview latensi rendah...");

        let tx = self.tx.clone();
        let ctx = ctx.clone();

        std::thread::spawn(move || {
            let mut child = match Command::new("ffmpeg")
                .args([
                    "-loglevel",
                    "error",
                    "-fflags",
                    "nobuffer",
                    "-flags",
                    "low_delay",
                    "-avioflags",
                    "direct",
                    "-rtsp_transport",
                    "tcp",
                    "-analyzeduration",
                    "100000",
                    "-probesize",
                    "100000",
                    "-i",
                    &auth_rtsp,
                    "-an",
                    "-vf",
                    "scale=854:480:force_original_aspect_ratio=decrease,pad=854:480:(ow-iw)/2:(oh-ih)/2",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "-",
                ])
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(UiEvent::LiveStreamStopped(format!(
                        "Gagal menjalankan ffmpeg: {}",
                        e
                    )));
                    ctx.request_repaint();
                    return;
                }
            };

            let Some(mut stdout) = child.stdout.take() else {
                let _ = child.kill();
                let _ = tx.send(UiEvent::LiveStreamStopped(
                    "Gagal membaca output video ffmpeg".to_string(),
                ));
                ctx.request_repaint();
                return;
            };

            const W: usize = 854;
            const H: usize = 480;
            const FRAME_BYTES: usize = W * H * 3;
            let mut buf = vec![0u8; FRAME_BYTES];

            while !stop_flag.load(Ordering::Relaxed) {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                let img = egui::ColorImage::from_rgb([W, H], &buf);
                if tx.send(UiEvent::SnapshotFrame(img)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }

            let _ = child.kill();
            let _ = child.wait();

            if !stop_flag.load(Ordering::Relaxed) {
                let mut err_msg = String::new();
                if let Some(mut err_pipe) = child.stderr.take() {
                    let _ = err_pipe.read_to_string(&mut err_msg);
                }
                let msg = if err_msg.trim().is_empty() {
                    "Live video berhenti.".to_string()
                } else {
                    format!("Live video berhenti: {}", err_msg.trim())
                };
                let _ = tx.send(UiEvent::LiveStreamStopped(msg));
                ctx.request_repaint();
            }
        });
    }

}
