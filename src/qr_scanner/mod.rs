mod parser;

pub use parser::parse_v380_qr;

use anyhow::{bail, Context, Result};
use image::{imageops::FilterType, DynamicImage, RgbaImage};
use std::path::Path;
use crate::media::player::build_command;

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

pub fn decode_qr_from_webcam(video_device: &str, ffmpeg_path: Option<&str>) -> Result<QrConnectData> {
    let dev = if video_device.trim().is_empty() {
        "/dev/video0"
    } else {
        video_device.trim()
    };
    
    let output = build_command("ffmpeg", ffmpeg_path)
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

