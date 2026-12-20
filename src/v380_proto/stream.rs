use anyhow::{Context, Result};
use bytes::{BufMut, BytesMut};
use std::io::Write;
use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::media::player::build_command;
use super::{V380BinaryClient, V380Session};

impl V380BinaryClient {
    pub async fn stream_video_to_mpv(
        ip: &str,
        session: &V380Session,
        substream: bool,
        audio_enabled: bool,
        mpv_path: Option<&str>,
    ) -> Result<()> {
        let _ = session.auth_mode;
        let mut media = Self::connect(ip, session.media_port).await?;


        let mut req = BytesMut::with_capacity(256);
        req.put_u32_le(0x012F);
        req.put_u32_le(session.device_id);
        req.put_u32_le(session.session_id);
        req.put_u32_le(0);
        req.put_u32_le(if substream { 1 } else { 0 });
        req.resize(256, 0);

        media.stream.write_all(&req).await?;
        media.stream.flush().await?;

        let mute_arg = if audio_enabled {
            "--mute=no"
        } else {
            "--mute=yes"
        };
        let mut player = build_command("mpv", mpv_path)
            .args([
                "--no-cache",
                "--untimed",
                "--profile=low-latency",
                mute_arg,
                "-",
            ])
            .stdin(Stdio::piped())
            .spawn()
            .context("Gagal menjalankan mpv (pastikan 'mpv' sudah terpasang)")?;

        let mut stdin = player.stdin.take().context("Gagal membuka stdin mpv")?;

        let mut buf = vec![0u8; 65536];
        loop {
            let n = media.stream.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            if stdin.write_all(&buf[..n]).is_err() {
                break;
            }
        }

        let _ = player.wait();
        Ok(())
    }

}
