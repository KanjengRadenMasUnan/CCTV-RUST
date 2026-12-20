use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde_json::Value;

use super::QrConnectData;

fn extract_json_field(val: &Value, keys: &[&str]) -> Option<String> {
    if let Value::Object(map) = val {
        for (k, v) in map {
            let kl = k.to_lowercase();
            if keys.iter().any(|target| kl == *target) {
                if let Some(s) = v.as_str() {
                    if !s.trim().is_empty() {
                        return Some(s.trim().to_string());
                    }
                } else if let Some(n) = v.as_u64() {
                    return Some(n.to_string());
                }
            }
        }

        for v in map.values() {
            if let Some(found) = extract_json_field(v, keys) {
                return Some(found);
            }
        }
    }
    None
}

fn find_digit_sequence(text: &str) -> Option<String> {
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            current.push(ch);
        } else {
            if (7..=12).contains(&current.len()) {
                return Some(current);
            }
            current.clear();
        }
    }
    if (7..=12).contains(&current.len()) {
        return Some(current);
    }
    None
}


pub fn parse_v380_qr(raw_text: &str) -> QrConnectData {
    let trimmed = raw_text.trim();
    let mut candidates = vec![trimmed.to_string()];


    if let Ok(decoded_bytes) = BASE64.decode(trimmed) {
        if let Ok(decoded_str) = String::from_utf8(decoded_bytes) {
            candidates.push(decoded_str);
        }
    }

    let id_keys = ["id", "devid", "deviceid", "device_id", "uid", "sn", "serial"];
    let user_keys = ["user", "username", "account", "acc"];
    let pass_keys = ["pwd", "password", "pass", "passwd"];

    let mut result = QrConnectData::default();


    for text in &candidates {

        if let Ok(json_val) = serde_json::from_str::<Value>(text) {
            if result.device_id.is_none() {
                result.device_id = extract_json_field(&json_val, &id_keys);
            }
            if result.username.is_none() {
                result.username = extract_json_field(&json_val, &user_keys);
            }
            if result.password.is_none() {
                result.password = extract_json_field(&json_val, &pass_keys);
            }
        }


        let query_part = text.split_once('?').map(|(_, q)| q).unwrap_or(text);
        for pair in query_part.split(['&', ';']) {
            if let Some((k, v)) = pair.split_once('=') {
                let kl = k.trim().to_lowercase();
                let val = v.trim();
                if val.is_empty() {
                    continue;
                }
                if result.device_id.is_none() && id_keys.contains(&kl.as_str()) {
                    result.device_id = Some(val.to_string());
                } else if result.username.is_none() && user_keys.contains(&kl.as_str()) {
                    result.username = Some(val.to_string());
                } else if result.password.is_none() && pass_keys.contains(&kl.as_str()) {
                    result.password = Some(val.to_string());
                }
            }
        }


        for sep in [',', '|', ':'] {
            let parts: Vec<&str> = text.split(sep).map(|s| s.trim()).collect();
            if parts.len() >= 2 && (7..=12).contains(&parts[0].len()) && parts[0].chars().all(|c| c.is_ascii_digit()) {
                if result.device_id.is_none() {
                    result.device_id = Some(parts[0].to_string());
                }
                if parts.len() >= 3 && result.username.is_none() && result.password.is_none() {
                    result.username = Some(parts[1].to_string());
                    result.password = Some(parts[2].to_string());
                }
            }
        }


        if result.device_id.is_none() {
            result.device_id = find_digit_sequence(text);
        }
    }

    result
}
