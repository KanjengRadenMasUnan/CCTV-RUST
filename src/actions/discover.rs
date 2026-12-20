use eframe::egui;

use crate::app::{UiEvent, V380App};
use crate::discovery::discover_lan;

impl V380App {
    pub fn trigger_discover(&mut self, ctx: &egui::Context) {
        let target_ip = self.config.ip.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.push_log("Memindai jaringan lokal (WS-Discovery + TCP 8800/8899/554)...");

        self.rt.spawn(async move {
            match discover_lan(&target_ip).await {
                Ok(items) => {
                    let count = items.len();
                    let _ = tx.send(UiEvent::Discovered(items));
                    if count == 0 {
                        let _ = tx.send(UiEvent::Log(
                            "Scan LAN selesai: tidak ditemukan kamera aktif.".to_string(),
                        ));
                    } else {
                        let _ = tx.send(UiEvent::Log(format!(
                            "Scan LAN selesai: {} perangkat terdeteksi.",
                            count
                        )));
                    }
                }
                Err(e) => {
                    let _ = tx.send(UiEvent::Log(format!("Error scan LAN: {}", e)));
                }
            }
            ctx.request_repaint();
        });
    }

}
