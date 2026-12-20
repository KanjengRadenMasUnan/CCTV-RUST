use anyhow::{bail, Result};
use eframe::egui;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::app::{UiEvent, V380App};
use crate::media::player::build_command;
use crate::v380_proto::V380BinaryClient;

impl V380App {
    pub fn trigger_stream_mpv(&mut self, ctx: &egui::Context, substream: bool) {
        let cfg = self.config.clone();
        let audio_enabled = self.audio_enabled;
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
                V380BinaryClient::stream_video_to_mpv(ip, &session, substream, audio_enabled)
                    .await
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
        let auth_uri = self.build_auth_rtsp_uri();
        let mute_arg = if self.audio_enabled {
            "--mute=no"
        } else {
            "--mute=yes"
        };

        let mut cmd = build_command("mpv", None);
        cmd.args([
            "--no-cache",
            "--untimed",
            "--profile=low-latency",
        ]);
        if let Some(t) = self.config.rtsp_transport.mpv_arg() {
            cmd.arg(t);
        }
        cmd.args([
            "--demuxer-lavf-o=fflags=+nobuffer+discardcorrupt",
            mute_arg,
            &auth_uri,
        ]);

        match cmd.spawn()
        {
            Ok(_) => self.push_log("Menjalankan mpv latensi rendah (RTSP TCP)..."),
            Err(e) => self.push_log(format!("Gagal menjalankan mpv: {}", e)),
        }
    }

        pub fn build_auth_rtsp_uri(&self) -> String {
        let user = self.config.username.trim();
        let pass = &self.config.password;
        if let Some(rest) = self.stream_uri.strip_prefix("rtsp://") {
            if rest.contains('@') || user.is_empty() {
                self.stream_uri.clone()
            } else {
                format!("rtsp://{}:{}@{}", user, pass, rest)
            }
        } else {
            self.stream_uri.clone()
        }
    }

     pub fn set_video_fullscreen(&mut self, fullscreen: bool) {
        self.video_fullscreen = fullscreen;
    }

    pub fn stop_live_audio(&mut self) {
        self.audio_session_id = self.audio_session_id.wrapping_add(1);
        if let Some(flag) = self.audio_stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(child_handle) = self.audio_child.take() {
            if let Ok(mut guard) = child_handle.lock() {
                if let Some(child) = guard.as_mut() {
                    let _ = child.kill();
                }
            }
        }
    }

    pub fn start_live_audio(&mut self, ctx: &egui::Context) {
        self.stop_live_audio();
        if !self.live_streaming || !self.audio_enabled || self.stream_uri.is_empty() {
            return;
        }

        let session_id = self.audio_session_id;
        let auth_rtsp = self.build_auth_rtsp_uri();
        let stop_flag = Arc::new(AtomicBool::new(false));
        let child_handle: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        self.audio_stop_flag = Some(stop_flag.clone());
        self.audio_child = Some(child_handle.clone());

        let tx = self.tx.clone();
        let ctx = ctx.clone();

        std::thread::spawn(move || {
            let mut child = match build_command("mpv", None)
                .args([
                    "--no-video",
                    "--no-terminal",
                    "--no-cache",
                    "--untimed",
                    "--profile=low-latency",
                    "--rtsp-transport=tcp",
                    "--demuxer-lavf-o=fflags=+nobuffer+discardcorrupt",
                    "--mute=no",
                    &auth_rtsp,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(UiEvent::AudioStopped {
                        session_id,
                        message: format!("Gagal menjalankan audio mpv: {}", e),
                    });
                    ctx.request_repaint();
                    return;
                }
            };

            let err_handle = child.stderr.take().map(|mut err_pipe| {
                std::thread::spawn(move || {
                    let mut err_msg = String::new();
                    let _ = err_pipe.read_to_string(&mut err_msg);
                    err_msg
                })
            });

            if let Ok(mut guard) = child_handle.lock() {
                *guard = Some(child);
            }

            while !stop_flag.load(Ordering::Relaxed) {
                let exited = if let Ok(mut guard) = child_handle.lock() {
                    if let Some(c) = guard.as_mut() {
                        !matches!(c.try_wait(), Ok(None))
                    } else {
                        true
                    }
                } else {
                    true
                };
                if exited {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(80));
            }

            if let Ok(mut guard) = child_handle.lock() {
                if let Some(mut c) = guard.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }

            let err_msg = err_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();

            if !stop_flag.load(Ordering::Relaxed) {
                let message = if err_msg.trim().is_empty() {
                    "Audio berhenti atau kamera tidak mengirim stream suara.".to_string()
                } else {
                    format!("Audio berhenti: {}", err_msg.trim())
                };
                let _ = tx.send(UiEvent::AudioStopped {
                    session_id,
                    message,
                });
                ctx.request_repaint();
            }
        });
    }

    pub fn toggle_audio(&mut self, ctx: &egui::Context) {
        self.audio_enabled = !self.audio_enabled;
        if self.audio_enabled {
            if self.live_streaming {
                self.start_live_audio(ctx);
                self.push_log("Suara live diaktifkan.");
            } else {
                self.push_log("Suara diaktifkan (akan aktif saat live video/mpv dijalankan).");
            }
        } else {
            self.stop_live_audio();
            self.push_log("Suara dinonaktifkan (mute).");
        }
    }

    pub fn stop_live_preview(&mut self) {
        self.stop_live_audio();
        self.live_session_id = self.live_session_id.wrapping_add(1);
        if let Some(flag) = self.live_stop_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        if let Some(child_handle) = self.live_child.take() {
            if let Ok(mut guard) = child_handle.lock() {
                if let Some(child) = guard.as_mut() {
                    let _ = child.kill();
                }
            }
        }
        if let Ok(mut slot) = self.live_frame_slot.lock() {
            *slot = None;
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

        let session_id = self.live_session_id;
        let auth_rtsp = self.build_auth_rtsp_uri();
        let transport_arg = self.config.rtsp_transport.ffmpeg_arg().map(|s| s.to_string());
        let stop_flag = Arc::new(AtomicBool::new(false));
        let child_handle: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
        let frame_slot = self.live_frame_slot.clone();

        self.live_stop_flag = Some(stop_flag.clone());
        self.live_child = Some(child_handle.clone());
        self.live_streaming = true;
        self.sidebar_auto_collapsed = false;
        self.push_log("Memulai live video preview latensi rendah...");

        let audio_ctx = ctx.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        std::thread::spawn(move || {
            let mut cmd = build_command("ffmpeg", None);
            cmd.args([
                "-loglevel",
                "error",
                "-fflags",
                "nobuffer",
                "-flags",
                "low_delay",
                "-avioflags",
                "direct",
            ]);
            if let Some(t) = &transport_arg {
                cmd.args(["-rtsp_transport", t]);
            }
            cmd.args([
                "-analyzeduration",
                "100000",
                "-probesize",
                "100000",
                "-i",
                &auth_rtsp,
                "-an",
                "-vf",
                "scale=1280:720",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
            let mut child = match cmd.spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send(UiEvent::LiveStreamStopped {
                        session_id,
                        message: format!("Gagal menjalankan ffmpeg: {}", e),
                    });
                    ctx.request_repaint();
                    return;
                }
            };

            let Some(mut stdout) = child.stdout.take() else {
                let _ = child.kill();
                let _ = child.wait();
                let _ = tx.send(UiEvent::LiveStreamStopped {
                    session_id,
                    message: "Gagal membaca output video ffmpeg".to_string(),
                });
                ctx.request_repaint();
                return;
            };

            let err_handle = child.stderr.take().map(|mut err_pipe| {
                std::thread::spawn(move || {
                    let mut err_msg = String::new();
                    let _ = err_pipe.read_to_string(&mut err_msg);
                    err_msg
                })
            });

            if let Ok(mut guard) = child_handle.lock() {
                *guard = Some(child);
            }

            if stop_flag.load(Ordering::Relaxed) {
                if let Ok(mut guard) = child_handle.lock() {
                    if let Some(mut c) = guard.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
                if let Some(h) = err_handle {
                    let _ = h.join();
                }
                return;
            }

            const W: usize = 1280;
            const H: usize = 720;
            const FRAME_BYTES: usize = W * H * 3;
            let mut buf = vec![0u8; FRAME_BYTES];

            while !stop_flag.load(Ordering::Relaxed) {
                if stdout.read_exact(&mut buf).is_err() {
                    break;
                }
                let img = egui::ColorImage::from_rgb([W, H], &buf);
                if !stop_flag.load(Ordering::Relaxed) {
                    if let Ok(mut slot) = frame_slot.lock() {
                        *slot = Some(img);
                    }
                    ctx.request_repaint();
                }
            }

            if let Ok(mut guard) = child_handle.lock() {
                if let Some(mut c) = guard.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }

            let err_msg = err_handle
                .and_then(|h| h.join().ok())
                .unwrap_or_default();

            if !stop_flag.load(Ordering::Relaxed) {
                let message = if err_msg.trim().is_empty() {
                    "Live video berhenti.".to_string()
                } else {
                    format!("Live video berhenti: {}", err_msg.trim())
                };
                let _ = tx.send(UiEvent::LiveStreamStopped {
                    session_id,
                    message,
                });
                ctx.request_repaint();
            }
        });

        if self.audio_enabled {
            self.start_live_audio(&audio_ctx);
        }
    }

}
