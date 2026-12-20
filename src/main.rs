mod actions;
mod app;
mod config;
mod media;
mod onvif;
mod qr_scanner;
mod utils;
mod v380_proto;
mod discovery;

use eframe::egui;
use std::sync::Arc;

use app::V380App;

fn main() -> eframe::Result<()> {
    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("Gagal membuat Tokio runtime"),
    );
    let _tokio_guard = rt.enter();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([940.0, 640.0]),
        ..Default::default()
    };

    eframe::run_native(
        "V380 CCTV Control Center",
        options,
        Box::new(move |cc| Ok(Box::new(V380App::new(cc, rt)))),
    )
}

