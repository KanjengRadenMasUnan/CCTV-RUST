use eframe::egui;
use std::time::Duration;

use crate::config::CameraDriver;
use super::V380App;

impl eframe::App for V380App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.video_fullscreen && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.set_video_fullscreen(false);
        }

        if self.config.driver == CameraDriver::V380Legacy
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V))
        {
            self.trigger_qr_clipboard(ctx);
        }

        self.handle_ui_events(ctx);

        let next_live_frame = self
            .live_frame_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if let Some(img) = next_live_frame {
            if self.live_streaming && !self.sidebar_auto_collapsed {
                self.show_sidebar = false;
                self.sidebar_auto_collapsed = true;
            }
            if let Some(tex) = &mut self.snapshot_tex {
                tex.set(img, egui::TextureOptions::LINEAR);
            } else {
                self.snapshot_tex = Some(ctx.load_texture(
                    "snapshot_preview",
                    img,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }

        if self.auto_snapshot
            && !self.snapshot_in_flight
            && self.last_snapshot_req.elapsed() >= Duration::from_millis(self.snapshot_interval_ms)
        {
            self.trigger_snapshot(ctx);
        }

        if self.auto_snapshot || self.snapshot_in_flight {
            ctx.request_repaint_after(Duration::from_millis(150));
        }

        if self.video_fullscreen {
            self.show_fullscreen_ui(ctx);
            return;
        }

        self.show_top_bar(ctx);
        self.show_log_panel(ctx);
        if self.show_sidebar {
            self.show_sidebar_ui(ctx);
        }
        self.show_central_panel(ctx);
    }
}

impl Drop for V380App {
    fn drop(&mut self) {
        self.stop_live_preview();
    }
}
