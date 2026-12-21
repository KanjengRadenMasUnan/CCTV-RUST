mod probe;
mod types;
mod ws_probe;

pub use probe::detect_local_prefix;
pub use types::DiscoveredCamera;
use probe::{merge_source, probe_onvif_endpoint, probe_tcp_port};
use ws_probe::send_and_collect_udp;

use anyhow::Result;
use std::collections::BTreeMap;
use tokio::task::JoinSet;

pub async fn discover_lan(target_ip: &str) -> Result<Vec<DiscoveredCamera>> {
    let mut found: BTreeMap<String, DiscoveredCamera> = BTreeMap::new();
    let prefix = detect_local_prefix();
    let _ = send_and_collect_udp(target_ip, prefix, &mut found).await;
    let mut set = JoinSet::new();
    for host in 1..=254u8 {
        let ip = format!("{}.{}.{}.{}", prefix[0], prefix[1], prefix[2], host);
        set.spawn(async move {
            let (p8800, p8899, p554) = tokio::join!(
                probe_tcp_port(&ip, 8800, 400),
                probe_tcp_port(&ip, 8899, 400),
                probe_tcp_port(&ip, 554, 400)
            );
            if p8800.is_some() || p8899.is_some() || p554.is_some() {
                Some((ip, p8800, p8899, p554))
            } else {
                None
            }
        });
    }

    while let Some(res) = set.join_next().await {
        if let Ok(Some((ip, p8800, p8899, p554))) = res {
            let entry = found.entry(ip.clone()).or_insert_with(|| DiscoveredCamera {
                ip,
                onvif_port: None,
                binary_port: None,
                rtsp_port: None,
                onvif_path: "/onvif/device_service".to_string(),
                xaddrs: String::new(),
                source: String::new(),
            });
            if p8800.is_some() {
                entry.binary_port = p8800;
            }
            if entry.onvif_port.is_none() && p8899.is_some() {
                entry.onvif_port = p8899;
            }
            if p554.is_some() {
                entry.rtsp_port = p554;
            }
            merge_source(&mut entry.source, "TCP");
        }
    }

    let pending_ips: Vec<String> = found
        .values()
        .filter(|cam| cam.onvif_port.is_none())
        .map(|cam| cam.ip.clone())
        .collect();
    let mut onvif_set = JoinSet::new();
    for ip in pending_ips {
        onvif_set.spawn(async move {
            probe_onvif_endpoint(&ip, &[80, 8000, 8080, 2020, 8899])
                .await
                .map(|(port, path)| (ip, port, path))
        });
    }
    while let Some(res) = onvif_set.join_next().await {
        if let Ok(Some((ip, port, path))) = res {
            if let Some(entry) = found.get_mut(&ip) {
                entry.onvif_port = Some(port);
                entry.onvif_path = path;
                merge_source(&mut entry.source, "ONVIF-Probe");
            }
        }
    }

    Ok(found.into_values().collect())
}
