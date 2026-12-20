use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use image::{imageops::FilterType, DynamicImage, RgbaImage};
use serde_json::Value;
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct QrConnectData {
    pub device_id: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
}

fn try_decode_gray(gray: &image::GrayImage) -> Option<String> {
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(
        gray.width() as usize,
        gray.height() as usize,
        |x, y| gray.get_pixel(x as u32, y as u32)[0],
    );
    let grids = prepared.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}


pub fn decode_qr_from_image(img: DynamicImage) -> Result<String> {
    let gray = img.to_luma8();
    if let Some(text) = try_decode_gray(&gray) {
        return Ok(text);
    }


    let mut inverted = gray.clone();
    for p in inverted.pixels_mut() {
        p[0] = 255 - p[0];
    }
    if let Some(text) = try_decode_gray(&inverted) {
        return Ok(text);
    }


    if gray.width() < 900 || gray.height() < 900 {
        let upscaled = image::imageops::resize(
            &gray,
            gray.width() * 2,
            gray.height() * 2,
            FilterType::Lanczos3,
        );
        if let Some(text) = try_decode_gray(&upscaled) {
            return Ok(text);
        }
    }

    bail!("QR Code tidak terdeteksi pada gambar. Pastikan kode QR terlihat jelas dan tidak terpotong.")
}

pub fn decode_qr_from_file(path: &Path) -> Result<QrConnectData> {
    let img = image::open(path)
        .with_context(|| format!("Gagal membuka file gambar: {}", path.display()))?;
    let raw = decode_qr_from_image(img)?;
    Ok(parse_v380_qr(&raw))
}

pub fn decode_qr_from_clipboard() -> Result<QrConnectData> {
    let mut clipboard =
        arboard::Clipboard::new().context("Gagal mengakses clipboard sistem Linux")?;
    let img_data = clipboard
        .get_image()
        .context("Tidak ada gambar di clipboard. Salin/Screenshot QR terlebih dahulu.")?;

    let rgba = RgbaImage::from_raw(
        img_data.width as u32,
        img_data.height as u32,
        img_data.bytes.into_owned(),
    )
    .context("Data gambar clipboard tidak valid")?;

    let raw = decode_qr_from_image(DynamicImage::ImageRgba8(rgba))?;
    Ok(parse_v380_qr(&raw))
}

pub fn decode_qr_from_webcam(video_device: &str) -> Result<QrConnectData> {
    let dev = if video_device.trim().is_empty() {
        "/dev/video0"
    } else {
        video_device.trim()
    };

    let output = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "v4l2",
            "-i",
            dev,
            "-frames:v",
            "1",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ])
        .output()
        .context("Gagal menjalankan ffmpeg (pastikan 'ffmpeg' terpasang: sudo pacman -S ffmpeg)")?;

    if !output.status.success() || output.stdout.is_empty() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        bail!(
            "Gagal mengambil gambar dari webcam ({}): {}",
            dev,
            err_msg.trim()
        );
    }

    let img = image::load_from_memory(&output.stdout)
        .context("Frame webcam tidak valid")?;
    let raw = decode_qr_from_image(img)?;
    Ok(parse_v380_qr(&raw))
}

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
