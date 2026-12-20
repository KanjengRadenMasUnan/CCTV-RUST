use eframe::egui;
use std::io::Read;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::app::{UiEvent, V380App};
use crate::media::player::build_command;

impl V380App {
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
        let mpv_path = self.mpv_path.clone();
        let transport_arg = self.config.rtsp_transport.mpv_arg().map(|s| s.to_string());
        let stop_flag = Arc::new(AtomicBool::new(false));
        let child_handle: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));

        self.audio_stop_flag = Some(stop_flag.clone());
        self.audio_child = Some(child_handle.clone());

        let tx = self.tx.clone();
        let ctx = ctx.clone();

        std::thread::spawn(move || {
            let mut cmd = build_command("mpv", mpv_path.as_deref());
            cmd.args([
                "--no-video",
                "--no-terminal",
                "--no-cache",
                "--untimed",
                "--profile=low-latency",
            ]);
            if let Some(t) = &transport_arg {
                cmd.arg(t);
            }
            let mut child = match cmd
                .args([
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

            let err_msg = err_handle.and_then(|h| h.join().ok()).unwrap_or_default();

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

}
