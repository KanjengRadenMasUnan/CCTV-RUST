use anyhow::Result;
use eframe::egui;
use std::sync::mpsc::Sender;
use std::sync::Arc;
use tokio::runtime::Runtime;

use crate::app::{UiEvent, V380App};
use crate::qr_scanner::{
    decode_qr_from_clipboard, decode_qr_from_file, decode_qr_from_webcam, QrConnectData,
};
use crate::v380_proto::auto_find_camera_ip;

impl V380App {
    pub fn process_qr_result(
        rt: &Arc<Runtime>,
        tx: &Sender<UiEvent>,
        ctx: &egui::Context,
        known_ip: String,
        qr_res: Result<QrConnectData>,
    ) {
        match qr_res {
            Ok(qr) => {
                let _ = tx.send(UiEvent::Log(format!(
                    "QR terbaca -> ID: {} | User: {} | Password: {}",
                    qr.device_id.as_deref().unwrap_or("(tidak ada)"),
                    qr.username.as_deref().unwrap_or("(default)"),
                    if qr.password.is_some() {
                        "terisi dari QR"
                    } else {
                        "(kosong)"
                    }
                )));
                let _ = tx.send(UiEvent::Log(
                    "Mencari IP kamera di jaringan lokal secara otomatis...".to_string(),
                ));

                let dev_id_num = qr
                    .device_id
                    .as_deref()
                    .and_then(|s| s.trim().parse::<u32>().ok());
                let tx_clone = tx.clone();
                let ctx_clone = ctx.clone();

                rt.spawn(async move {
                    let found_ip = match auto_find_camera_ip(&known_ip, dev_id_num).await {
                        Ok(ip) => {
                            let _ = tx_clone.send(UiEvent::Log(format!(
                                "Kamera ditemukan pada IP: {}",
                                ip
                            )));
                            Some(ip)
                        }
                        Err(e) => {
                            let _ = tx_clone.send(UiEvent::Log(format!(
                                "Pencarian IP otomatis: {}",
                                e
                            )));
                            None
                        }
                    };
                    let _ = tx_clone.send(UiEvent::QrAutoProvisioned { qr, found_ip });
                    ctx_clone.request_repaint();
                });
            }
            Err(e) => {
                let _ = tx.send(UiEvent::Log(format!("Gagal memindai QR: {}", e)));
                ctx.request_repaint();
            }
        }
    }

     pub fn trigger_qr_file(&mut self, ctx: &egui::Context) {
        let rt = self.rt.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let known_ip = self.config.ip.clone();

        self.rt.spawn(async move {
            let picked = rfd::AsyncFileDialog::new()
                .set_title("Pilih Gambar / Screenshot QR V380")
                .add_filter("Gambar QR", &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
                .await;

            if let Some(file) = picked {
                let path = file.path().to_path_buf();
                let res = tokio::task::spawn_blocking(move || decode_qr_from_file(&path))
                    .await
                    .unwrap_or_else(|e| Err(anyhow::anyhow!("Task decode gagal: {}", e)));
                Self::process_qr_result(&rt, &tx, &ctx, known_ip, res);
            }
        });
    }


    pub fn trigger_qr_clipboard(&mut self, ctx: &egui::Context) {
        let rt = self.rt.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let known_ip = self.config.ip.clone();

        std::thread::spawn(move || {
            let res = decode_qr_from_clipboard();
            Self::process_qr_result(&rt, &tx, &ctx, known_ip, res);
        });
    }

    pub fn trigger_qr_webcam(&mut self, ctx: &egui::Context) {
        let rt = self.rt.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let known_ip = self.config.ip.clone();
        let cam_dev = self.config.webcam_device.clone();
        let ffmpeg_path = self.ffmpeg_path.clone();
        self.push_log("Mengambil frame dari webcam untuk memindai QR...");

        std::thread::spawn(move || {
            let res = decode_qr_from_webcam(&cam_dev, ffmpeg_path.as_deref());
            Self::process_qr_result(&rt, &tx, &ctx, known_ip, res);
        });
    }

}
