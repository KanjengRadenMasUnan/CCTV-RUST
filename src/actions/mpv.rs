use anyhow::{bail, Result};
use eframe::egui;

use crate::app::{UiEvent, V380App};
use crate::config::build_auth_rtsp_url;
use crate::media::player::build_command;
use crate::v380_proto::V380BinaryClient;

impl V380App {
    pub fn trigger_stream_mpv(&mut self, ctx: &egui::Context, substream: bool) {
        let cfg = self.config.clone();
        let audio_enabled = self.audio_enabled;
        let mpv_path = self.mpv_path.clone();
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
                if let Some(warn) = &session.auth_warning {
                    let _ = tx.send(UiEvent::Log(format!("Peringatan: {}", warn)));
                }
                V380BinaryClient::stream_video_to_mpv(
                    ip,
                    &session,
                    substream,
                    audio_enabled,
                    mpv_path.as_deref(),
                )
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

        let mut cmd = build_command("mpv", self.mpv_path.as_deref());
        cmd.args(["--no-cache", "--untimed", "--profile=low-latency"]);
        if let Some(t) = self.config.rtsp_transport.mpv_arg() {
            cmd.arg(t);
        }
        cmd.args([
            "--demuxer-lavf-o=fflags=+nobuffer+discardcorrupt",
            mute_arg,
            &auth_uri,
        ]);

        match cmd.spawn() {
            Ok(_) => self.push_log(format!(
                "Menjalankan mpv latensi rendah (RTSP {})...",
                self.config.rtsp_transport.label()
            )),
            Err(e) => self.push_log(format!("Gagal menjalankan mpv: {}", e)),
        }
    }

    pub fn build_auth_rtsp_uri(&self) -> String {
        build_auth_rtsp_url(
            &self.stream_uri,
            self.config.username.trim(),
            &self.config.password,
        )
    }

    pub fn set_video_fullscreen(&mut self, fullscreen: bool) {
        self.video_fullscreen = fullscreen;
    }
}
