use anyhow::{bail, Context, Result};
use eframe::egui;

use crate::app::{UiEvent, V380App};
use crate::utils::parse_hex;
use crate::v380_proto::V380BinaryClient;

impl V380App {
    pub fn trigger_storage_action(&mut self, ctx: &egui::Context, format_card: bool) {
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<Vec<u8>> = async {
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
                        "Login port {} ditolak (CMD: 0x{:04X}, Status: 0x{:04X}). Pastikan Device ID & Password benar.",
                        bin_port,
                        cmd,
                        code
                    ),
                };
                if let Some(warn) = &session.auth_warning {
                    let _ = tx.send(UiEvent::Log(format!("Peringatan: {}", warn)));
                }

                if format_card {
                    client.format_sd_card(&session).await
                } else {
                    client.get_storage_info(&session).await
                }
            }
            .await;

            match res {
                Ok(reply) => {
                    let label = if format_card {
                        "Format/Reset MicroSD"
                    } else {
                        "Status MicroSD"
                    };
                    let preview_len = reply.len().min(64);
                    let _ = tx.send(UiEvent::Log(format!(
                        "{} -> Respons ({} bytes): {:02X?}",
                        label,
                        reply.len(),
                        &reply[..preview_len]
                    )));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("Error MicroSD: {}", e)));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_custom_binary(&mut self, ctx: &egui::Context) {
        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<Vec<u8>> = async {
                let ip = cfg.ip.trim();
                if ip.is_empty() {
                    bail!("IP Kamera wajib diisi");
                }
                let bin_port = cfg.parsed_binary_port()?;
                let cmd_clean = cfg.custom_cmd_hex.trim().trim_start_matches("0x");
                if cmd_clean.is_empty() {
                    bail!("Command ID Hex wajib diisi (contoh: 012D)");
                }
                let cmd_id = u32::from_str_radix(cmd_clean, 16)
                    .context("Command ID harus berupa angka hex (contoh: 012D)")?;
                let payload = if cfg.custom_payload_hex.trim().is_empty() {
                    Vec::new()
                } else {
                    parse_hex(&cfg.custom_payload_hex)?
                };

                let mut client = V380BinaryClient::connect(ip, bin_port).await?;
                client.send_command(cmd_id, &payload).await
            }
            .await;

            match res {
                Ok(reply) => {
                    let preview_len = reply.len().min(64);
                    let _ = tx.send(UiEvent::Log(format!(
                        "Respons Paket Kustom ({} bytes): {:02X?}",
                        reply.len(),
                        &reply[..preview_len]
                    )));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("Gagal kirim paket biner: {}", e)));
                }
            }
            ctx.request_repaint();
        });
    }

    pub fn trigger_system_onvif(&mut self, ctx: &egui::Context, action: &'static str) {
        let cfg = self.config.clone();
        let caps = self.capabilities.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();

        self.rt.spawn(async move {
            let res: Result<String> = async {
                let onvif = cfg.make_onvif()?.with_capabilities(&caps);
                match action {
                    "reboot" => onvif.reboot().await,
                    "soft-reset" => onvif.factory_reset(false).await,
                    "hard-reset" => onvif.factory_reset(true).await,
                    _ => bail!("Aksi tidak dikenal"),
                }
            }
            .await;

            match res {
                Ok(_) => {
                    let _ = tx.send(UiEvent::Log(format!(
                        "Perintah sistem '{}' berhasil dikirim.",
                        action
                    )));
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("Perintah '{}' gagal: {}", action, e)));
                }
            }
            ctx.request_repaint();
        });
    }
}
