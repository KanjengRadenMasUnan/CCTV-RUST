use bytes::Buf;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::task::JoinSet;
use tokio::time::timeout;
use anyhow::Context;
use anyhow::Result;

use crate::discovery::detect_local_prefix;
use super::V380BinaryClient;

pub async fn find_camera_ip_exact(target_device_id: u32) -> Option<String> {
    if target_device_id == 0 {
        return None;
    }
    let prefix = detect_local_prefix();
    let mut set = JoinSet::new();
    for host in 1..=254u8 {
        let candidate_ip = format!("{}.{}.{}.{}", prefix[0], prefix[1], prefix[2], host);
        set.spawn(async move { check_v380_candidate(candidate_ip, Some(target_device_id)).await });
    }
    while let Some(res) = set.join_next().await {
        if let Ok(Some((ip, true))) = res {
            set.abort_all();
            return Some(ip);
        }
    }
    None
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

