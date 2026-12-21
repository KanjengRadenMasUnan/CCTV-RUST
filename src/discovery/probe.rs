use std::net::IpAddr;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::timeout;

pub fn detect_local_prefix() -> [u8; 3] {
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

pub fn extract_tag_text(xml: &str, local_name: &str) -> Option<String> {
    let mut search_from = 0;
    while let Some(lt_rel) = xml[search_from..].find('<') {
        let lt = search_from + lt_rel;
        let after_lt = &xml[lt + 1..];
        if after_lt.starts_with('/') || after_lt.starts_with('?') || after_lt.starts_with('!') {
            search_from = lt + 1;
            continue;
        }
        let gt_rel = after_lt.find('>')?;
        let tag_header = &after_lt[..gt_rel];
        let full_name = tag_header.split_whitespace().next().unwrap_or("");
        let local = full_name
            .rsplit(':')
            .next()
            .unwrap_or(full_name)
            .trim_end_matches('/');
        let content_start = lt + 1 + gt_rel + 1;
        if local == local_name && !tag_header.trim_end().ends_with('/') {
            let rest = &xml[content_start..];
            if let Some(end_rel) = rest.find("</") {
                let text = rest[..end_rel].trim();
                if !text.is_empty() {
                    return Some(text.to_string());
                }
            }
        }
        search_from = content_start;
    }
    None
}

pub fn parse_xaddr_endpoint(xaddrs: &str) -> Option<(String, u16, String)> {
    let mut ipv6_fallback: Option<(String, u16, String)> = None;
    for raw in xaddrs.split_whitespace() {
        let (scheme_default_port, rest) = if let Some(r) = raw.strip_prefix("http://") {
            (80u16, r)
        } else if let Some(r) = raw.strip_prefix("https://") {
            (443u16, r)
        } else {
            continue;
        };

        let (authority, path_raw) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, "/onvif/device_service"),
        };
        let path = path_raw
            .split('?')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or("/onvif/device_service")
            .to_string();

        if let Some(after_open) = authority.strip_prefix('[') {
            if let Some(close_idx) = after_open.find(']') {
                let host = &after_open[..close_idx];
                let port = after_open[close_idx + 1..]
                    .strip_prefix(':')
                    .and_then(|p| p.parse::<u16>().ok())
                    .unwrap_or(scheme_default_port);
                if ipv6_fallback.is_none() {
                    ipv6_fallback = Some((host.to_string(), port, path));
                }
            }
            continue;
        }

        let (host, port) = match authority.rsplit_once(':') {
            Some((h, p)) => match p.parse::<u16>() {
                Ok(parsed) => (h, parsed),
                Err(_) => (authority, scheme_default_port),
            },
            None => (authority, scheme_default_port),
        };
        if !host.is_empty() {
            return Some((host.to_string(), port, path));
        }
    }
    ipv6_fallback
}

pub fn merge_source(existing: &mut String, incoming: &str) {
    if existing.is_empty() {
        existing.push_str(incoming);
    } else if !existing.split('+').any(|s| s == incoming) {
        existing.push('+');
        existing.push_str(incoming);
    }
}

pub async fn probe_tcp_port(ip: &str, port: u16, ms: u64) -> Option<u16> {
    let addr = format!("{}:{}", ip, port);
    timeout(Duration::from_millis(ms), TcpStream::connect(&addr))
        .await
        .ok()
        .and_then(|r| r.ok())
        .map(|_| port)
}

pub async fn probe_onvif_endpoint(ip: &str, ports: &[u16]) -> Option<(u16, String)> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(1200))
        .build()
        .ok()?;
    let body = r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"><s:Body><GetSystemDateAndTime xmlns="http://www.onvif.org/ver10/device/wsdl"/></s:Body></s:Envelope>"#;
    for &port in ports {
        if probe_tcp_port(ip, port, 350).await.is_none() {
            continue;
        }
        let path = "/onvif/device_service";
        let url = format!("http://{}:{}{}", ip, port, path);
        if let Ok(resp) = client
            .post(&url)
            .header("Content-Type", "application/soap+xml; charset=utf-8")
            .body(body)
            .send()
            .await
        {
            let status = resp.status().as_u16();
            let ct = resp
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_lowercase();
            let text = resp.text().await.unwrap_or_default();
            let is_onvif = text.contains("GetSystemDateAndTimeResponse")
                || text.contains("UTCDateTime")
                || text.contains("onvif.org")
                || (matches!(status, 400 | 401) && (ct.contains("soap") || ct.contains("xml")));
            if is_onvif {
                return Some((port, path.to_string()));
            }
        }
    }
    None
}

