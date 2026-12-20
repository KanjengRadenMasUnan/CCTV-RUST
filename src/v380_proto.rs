use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
use aes::Aes128;
use anyhow::{bail, Context, Result};
use bytes::{Buf, BufMut, BytesMut};
use rand::RngCore;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::process::{Command, Stdio};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::task::JoinSet;
use tokio::time::timeout;

#[derive(Debug, Clone)]
pub struct V380Session {
    pub device_id: u32,
    pub session_id: u32,
    pub media_port: u16,
    pub auth_mode: &'static str,
}

fn encrypt_aes128_ecb(key_bytes: &[u8; 16], plaintext: &str) -> [u8; 16] {
    let key = GenericArray::from_slice(key_bytes);
    let cipher = Aes128::new(key);

    let mut block_bytes = [0u8; 16];
    let p_bytes = plaintext.as_bytes();
    let len = p_bytes.len().min(16);
    block_bytes[..len].copy_from_slice(&p_bytes[..len]);

    let block = GenericArray::from_mut_slice(&mut block_bytes);
    cipher.encrypt_block(block);
    block_bytes
}

fn generate_ascii_key() -> [u8; 16] {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut rng_bytes);
    let mut key = [0u8; 16];
    for (i, b) in rng_bytes.iter().enumerate() {
        key[i] = CHARSET[(*b as usize) % CHARSET.len()];
    }
    key
}

fn detect_local_prefix() -> [u8; 3] {
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("1.1.1.1:80").is_ok() {
            if let Ok(local_addr) = sock.local_addr() {
                if let IpAddr::V4(v4) = local_addr.ip() {
                    let o = v4.octets();
                    return [o[0], o[1], o[2]];
                }
            }
        }
    }
    [192, 168, 1]
}


async fn check_v380_candidate(ip: String, target_device_id: Option<u32>) -> Option<(String, bool)> {
    let addr_8800 = format!("{}:8800", ip);
    if let Ok(Ok(mut stream)) = timeout(Duration::from_millis(450), TcpStream::connect(&addr_8800)).await {
        let _ = stream.set_nodelay(true);
        if let Some(dev_id) = target_device_id {
            if dev_id > 0 {
                let pkt = V380BinaryClient::build_login_packet(dev_id, "admin", "", 1);
                if stream.write_all(&pkt).await.is_ok() {
                    let mut resp = [0u8; 16];
                    if let Ok(Ok(n)) = timeout(Duration::from_millis(600), stream.read(&mut resp)).await {
                        if n >= 8 {
                            let mut cur = &resp[..8];
                            let resp_cmd = cur.get_u32_le();
                            let status = cur.get_u32_le();


                            if resp_cmd == 0x0191 && status != 0x03FA {
                                return Some((ip, true));
                            }
                        }
                    }
                }
            }
        }
        return Some((ip, false));
    }

    let addr_8899 = format!("{}:8899", ip);
    if timeout(Duration::from_millis(400), TcpStream::connect(&addr_8899))
        .await
        .is_ok_and(|r| r.is_ok())
    {
        return Some((ip, false));
    }

    None
}


pub async fn auto_find_camera_ip(
    known_ip: &str,
    target_device_id: Option<u32>,
) -> Result<String> {
    if !known_ip.trim().is_empty() {
        if let Some((ip, matched)) =
            check_v380_candidate(known_ip.trim().to_string(), target_device_id).await
        {
            if matched || target_device_id.is_none() {
                return Ok(ip);
            }
        }
    }

    let prefix = detect_local_prefix();
    let mut set = JoinSet::new();

    for host in 1..=254u8 {
        let candidate_ip = format!("{}.{}.{}.{}", prefix[0], prefix[1], prefix[2], host);
        set.spawn(async move { check_v380_candidate(candidate_ip, target_device_id).await });
    }

    let mut fallback_ip: Option<String> = None;

    while let Some(res) = set.join_next().await {
        if let Ok(Some((ip, exact_match))) = res {
            if exact_match {
                set.abort_all();
                return Ok(ip);
            }
            if fallback_ip.is_none() {
                fallback_ip = Some(ip);
            }
        }
    }

    fallback_ip.with_context(|| {
        format!(
            "Tidak ditemukan kamera V380 aktif pada subnet {}.{}.{}.0/24",
            prefix[0], prefix[1], prefix[2]
        )
    })
}

pub async fn discover_lan(target_ip: &str) -> Result<Vec<String>> {
    let socket = UdpSocket::bind("0.0.0.0:0").await?;
    socket.set_broadcast(true)?;

    let mut uuid_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut uuid_bytes);
    let msg_id = format!(
        "uuid:{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
        u32::from_be_bytes(uuid_bytes[0..4].try_into().unwrap()),
        u16::from_be_bytes(uuid_bytes[4..6].try_into().unwrap()),
        u16::from_be_bytes(uuid_bytes[6..8].try_into().unwrap()),
        u16::from_be_bytes(uuid_bytes[8..10].try_into().unwrap()),
        u64::from_be_bytes([
            0,
            0,
            uuid_bytes[10],
            uuid_bytes[11],
            uuid_bytes[12],
            uuid_bytes[13],
            uuid_bytes[14],
            uuid_bytes[15],
        ])
    );

    let ws_probe = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
        <s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"
                    xmlns:a="http://schemas.xmlsoap.org/ws/2004/08/addressing"
                    xmlns:d="http://schemas.xmlsoap.org/ws/2005/04/discovery"
                    xmlns:dn="http://www.onvif.org/ver10/network/wsdl">
            <s:Header>
                <a:Action s:mustUnderstand="1">http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</a:Action>
                <a:MessageID>{}</a:MessageID>
                <a:To s:mustUnderstand="1">urn:schemas-xmlsoap-org:ws:2005:04:discovery</a:To>
            </s:Header>
            <s:Body>
                <d:Probe>
                    <d:Types>dn:NetworkVideoTransmitter</d:Types>
                </d:Probe>
            </s:Body>
        </s:Envelope>"#,
        msg_id
    );

    if !target_ip.trim().is_empty() {
        let _ = socket
            .send_to(ws_probe.as_bytes(), format!("{}:3702", target_ip.trim()))
            .await;
    }
    let _ = socket
        .send_to(ws_probe.as_bytes(), "239.255.255.250:3702")
        .await;

    let mut pkt_100 = BytesMut::with_capacity(256);
    pkt_100.put_u32_le(0x0064);
    pkt_100.put_u32_le(1022);
    pkt_100.resize(256, 0);

    let prefix = detect_local_prefix();
    for port in [10008u16, 10009, 37020] {
        if !target_ip.trim().is_empty() {
            let _ = socket
                .send_to(&pkt_100, format!("{}:{}", target_ip.trim(), port))
                .await;
        }
        let bcast = if let Ok(ip_v4) = target_ip.trim().parse::<Ipv4Addr>() {
            let o = ip_v4.octets();
            format!("{}.{}.{}.255:{}", o[0], o[1], o[2], port)
        } else {
            format!("{}.{}.{}.255:{}", prefix[0], prefix[1], prefix[2], port)
        };
        let _ = socket.send_to(&pkt_100, &bcast).await;
    }

    let mut results = Vec::new();
    let mut buf = vec![0u8; 4096];

    loop {
        match timeout(Duration::from_secs(2), socket.recv_from(&mut buf)).await {
            Ok(Ok((n, src))) => {
                let data = &buf[..n];
                if let Ok(text) = std::str::from_utf8(data) {
                    let mut xaddr = String::new();
                    if let Some(x1) = text.find("XAddrs>") {
                        let rest = &text[x1 + 7..];
                        if let Some(x2) = rest.find("</") {
                            xaddr = rest[..x2].trim().to_string();
                        }
                    }
                    results.push(format!("Ditemukan {} | XAddrs: {}", src.ip(), xaddr));
                } else {
                    results.push(format!(
                        "Respons UDP dari {} ({} bytes): {:02X?}",
                        src,
                        n,
                        &data[..n.min(32)]
                    ));
                }
            }
            _ => break,
        }
    }

    Ok(results)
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
                return Ok(Ok(V380Session {
                    device_id,
                    session_id,
                    media_port,
                    auth_mode: label,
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

    pub async fn stream_video_to_mpv(
        ip: &str,
        session: &V380Session,
        substream: bool,
        audio_enabled: bool,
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
        let mut player = Command::new("mpv")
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
