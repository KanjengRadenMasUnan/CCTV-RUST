use bytes::{BufMut, BytesMut};
use rand::RngCore;
use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use tokio::time::timeout;

use super::probe::{extract_tag_text, merge_source, parse_xaddr_endpoint};
use super::DiscoveredCamera;

pub async fn send_and_collect_udp(target_ip: &str, prefix: [u8; 3], found: &mut BTreeMap<String, DiscoveredCamera>) -> anyhow::Result<()> {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0").await {
        let _ = socket.set_broadcast(true);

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

        let trimmed_target = target_ip.trim();
        if !trimmed_target.is_empty() {
            let _ = socket
                .send_to(ws_probe.as_bytes(), format!("{}:3702", trimmed_target))
                .await;
        }
        let _ = socket
            .send_to(ws_probe.as_bytes(), "239.255.255.250:3702")
            .await;

        let mut pkt_100 = BytesMut::with_capacity(256);
        pkt_100.put_u32_le(0x0064);
        pkt_100.put_u32_le(1022);
        pkt_100.resize(256, 0);

        let local_bcast_prefix = format!("{}.{}.{}.255", prefix[0], prefix[1], prefix[2]);
        let target_bcast_prefix = trimmed_target.parse::<Ipv4Addr>().ok().map(|ip| {
            let o = ip.octets();
            format!("{}.{}.{}.255", o[0], o[1], o[2])
        });

        for port in [10008u16, 10009, 37020] {
            if !trimmed_target.is_empty() {
                let _ = socket
                    .send_to(&pkt_100, format!("{}:{}", trimmed_target, port))
                    .await;
            }
            let _ = socket
                .send_to(&pkt_100, format!("{}:{}", local_bcast_prefix, port))
                .await;
            if let Some(tb) = &target_bcast_prefix {
                if tb != &local_bcast_prefix {
                    let _ = socket
                        .send_to(&pkt_100, format!("{}:{}", tb, port))
                        .await;
                }
            }
        }

        let deadline = Instant::now() + Duration::from_millis(2200);
        let mut buf = vec![0u8; 4096];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            let wait_for = remaining.min(Duration::from_millis(500));
            match timeout(wait_for, socket.recv_from(&mut buf)).await {
                Ok(Ok((n, src))) => {
                    let data = &buf[..n];
                    let src_ip = src.ip().to_string();
                    if let Ok(text) = std::str::from_utf8(data) {
                        let xaddrs = extract_tag_text(text, "XAddrs").unwrap_or_default();
                        if let Some((ip, port, path)) = parse_xaddr_endpoint(&xaddrs) {
                            let entry = found.entry(ip.clone()).or_insert_with(|| DiscoveredCamera {
                                ip,
                                onvif_port: None,
                                binary_port: None,
                                rtsp_port: None,
                                onvif_path: "/onvif/device_service".to_string(),
                                xaddrs: String::new(),
                                source: String::new(),
                            });
                            entry.onvif_port = Some(port);
                            entry.onvif_path = path;
                            entry.xaddrs = xaddrs;
                            merge_source(&mut entry.source, "WS-Discovery");
                        } else if !src_ip.is_empty() {
                            let entry =
                                found
                                    .entry(src_ip.clone())
                                    .or_insert_with(|| DiscoveredCamera {
                                        ip: src_ip,
                                        onvif_port: None,
                                        binary_port: None,
                                        rtsp_port: None,
                                        onvif_path: "/onvif/device_service".to_string(),
                                        xaddrs: String::new(),
                                        source: String::new(),
                                    });
                            if !xaddrs.is_empty() {
                                entry.xaddrs = xaddrs;
                            }
                            merge_source(&mut entry.source, "UDP");
                        }
                    } else {
                        let entry = found
                            .entry(src_ip.clone())
                            .or_insert_with(|| DiscoveredCamera {
                                ip: src_ip,
                                onvif_port: None,
                                binary_port: None,
                                rtsp_port: None,
                                onvif_path: "/onvif/device_service".to_string(),
                                xaddrs: String::new(),
                                source: String::new(),
                            });
                        merge_source(&mut entry.source, "UDP-V380");
                    }
                }
                Ok(Err(_)) => break,
                Err(_) => {
                    if !found.is_empty() && Instant::now() + Duration::from_millis(800) >= deadline {
                        break;
                    }
                }
            }
        }
    }

    Ok(())
}
