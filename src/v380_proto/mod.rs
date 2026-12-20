mod crypto;
mod finder;
mod stream;

pub use finder::{auto_find_camera_ip, find_camera_ip_exact};
use crypto::{encrypt_aes128_ecb, generate_ascii_key};

use anyhow::{bail, Context, Result};
use bytes::{Buf, BufMut, BytesMut};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub const MAX_AES_PASSWORD_LEN: usize = 16;

#[derive(Debug, Clone)]
pub struct V380Session {
    pub device_id: u32,
    pub session_id: u32,
    pub media_port: u16,
    pub auth_mode: &'static str,
    pub auth_warning: Option<String>,
}



pub struct V380BinaryClient {
    stream: TcpStream,
}

impl V380BinaryClient {
    pub async fn connect(ip: &str, port: u16) -> Result<Self> {
        let addr = format!("{}:{}", ip.trim(), port);
        let stream = timeout(Duration::from_secs(5), TcpStream::connect(&addr))
            .await
            .context("Timeout saat menghubungi port V380")?
            .context("Gagal membuka koneksi TCP ke V380")?;

        stream.set_nodelay(true)?;
        Ok(Self { stream })
    }

    pub fn build_login_packet(
        device_id: u32,
        username: &str,
        password: &str,
        mode: u32,
    ) -> BytesMut {
        let mut pkt = BytesMut::with_capacity(256);
        pkt.put_u32_le(0x012D);
        pkt.put_u32_le(0x03FE);
        pkt.put_u32_le(device_id);
        pkt.put_u32_le(mode);

        let mut user_buf = [0u8; 32];
        let u_bytes = username.as_bytes();
        let u_len = u_bytes.len().min(31);
        user_buf[..u_len].copy_from_slice(&u_bytes[..u_len]);
        pkt.put_slice(&user_buf);

        let mut pass_buf = [0u8; 32];
        let mut dyn_key = [0u8; 16];

        match mode {
            1 => {
                let enc = encrypt_aes128_ecb(b"macrovideo+*#!^@", password);
                pass_buf[..16].copy_from_slice(&enc);
            }
            2 => {
                dyn_key = generate_ascii_key();
                let enc = encrypt_aes128_ecb(&dyn_key, password);
                pass_buf[..16].copy_from_slice(&enc);
            }
            _ => {
                let p_bytes = password.as_bytes();
                let p_len = p_bytes.len().min(31);
                pass_buf[..p_len].copy_from_slice(&p_bytes[..p_len]);
            }
        }
        pkt.put_slice(&pass_buf);
        pkt.put_slice(&dyn_key);

        pkt.resize(256, 0);
        pkt
    }

    pub async fn login(
        &mut self,
        ip: &str,
        port: u16,
        device_id: u32,
        username: &str,
        password: &str,
    ) -> Result<std::result::Result<V380Session, (u32, u32)>> {
        let attempts = [
            (1u32, "Static-AES"),
            (2u32, "Dynamic-AES"),
            (0u32, "Plaintext"),
        ];

        let mut last_err = (0u32, 0u32);

        for (idx, (mode, label)) in attempts.iter().enumerate() {
            if idx > 0 {
                *self = Self::connect(ip, port).await?;
            }
            let pkt = Self::build_login_packet(device_id, username, password, *mode);
            let reply = self.send_raw_packet(&pkt).await?;
            if reply.len() < 16 {
                bail!("Respons login terlalu pendek ({} bytes)", reply.len());
            }

            let mut cur = &reply[..16];
            let resp_cmd = cur.get_u32_le();
            let status_code = cur.get_u32_le();
            let f2 = cur.get_u32_le();
            let f3 = cur.get_u32_le();

            if status_code == 0x03E9 || status_code == 0 {
                let media_port = if (1024..=65535).contains(&f2) {
                    f2 as u16
                } else {
                    9800
                };
                let session_id = if f3 != 0 { f3 } else { f2 };
                let auth_warning = if *mode != 0 && password.len() > MAX_AES_PASSWORD_LEN {
                    Some(format!(
                        "Password melebihi {} byte; mode {} hanya mengenkripsi {} byte pertama.",
                        MAX_AES_PASSWORD_LEN, label, MAX_AES_PASSWORD_LEN
                    ))
                } else {
                    None
                };
                return Ok(Ok(V380Session {
                    device_id,
                    session_id,
                    media_port,
                    auth_mode: label,
                    auth_warning,
                }));
            }

            last_err = (resp_cmd, status_code);
            if status_code == 0x03FA {
                break;
            }
        }

        Ok(Err(last_err))
    }

    pub async fn get_storage_info(&mut self, session: &V380Session) -> Result<Vec<u8>> {
        let mut pkt = BytesMut::with_capacity(256);
        pkt.put_u32_le(0x0135);
        pkt.put_u32_le(session.device_id);
        pkt.put_u32_le(session.session_id);
        pkt.put_u32_le(0);
        pkt.resize(256, 0);
        self.send_raw_packet(&pkt).await
    }

    pub async fn format_sd_card(&mut self, session: &V380Session) -> Result<Vec<u8>> {
        let mut pkt = BytesMut::with_capacity(256);
        pkt.put_u32_le(0x0137);
        pkt.put_u32_le(session.device_id);
        pkt.put_u32_le(session.session_id);
        pkt.put_u32_le(1);
        pkt.resize(256, 0);
        self.send_raw_packet(&pkt).await
    }


    pub async fn send_command(&mut self, cmd_id: u32, payload: &[u8]) -> Result<Vec<u8>> {
        let mut buf = BytesMut::with_capacity(4 + payload.len());
        buf.put_u32_le(cmd_id);
        buf.put_slice(payload);
        self.send_raw_packet(&buf).await
    }

    pub async fn send_raw_packet(&mut self, raw_bytes: &[u8]) -> Result<Vec<u8>> {
        self.stream.write_all(raw_bytes).await?;
        self.stream.flush().await?;

        let mut resp = vec![0u8; 4096];
        let n = timeout(Duration::from_secs(5), self.stream.read(&mut resp))
            .await
            .context("Timeout menunggu balasan kamera")??;

        resp.truncate(n);
        Ok(resp)
    }
}
