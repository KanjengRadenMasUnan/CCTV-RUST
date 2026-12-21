use anyhow::{Context, Result};
use eframe::egui;
use std::sync::mpsc::Sender;
use tokio::runtime::Runtime;

use crate::app::UiEvent;
use crate::config::{CameraConfig, CameraDriver};
use crate::discovery::discover_lan;
use crate::onvif::{DeviceInfo, ImagingInfo, OnvifClient};
use crate::v380_proto::find_camera_ip_exact;

pub fn spawn_connect(rt: &Runtime, cfg: CameraConfig, tx: Sender<UiEvent>, ctx: egui::Context) {
        rt.spawn(async move {
            let res: Result<()> = async {
                let mut onvif = cfg.make_onvif()?;
                onvif.sync_time_offset().await;
                let mut resolved_endpoint: Option<(String, String, String)> = None;

                let mut skipped_device_info_err: Option<String> = None;
                let (info, profiles) = match onvif.get_device_info().await {
                    Ok(i) => {
                        onvif.resolve_services().await;
                        let p = onvif.get_profiles().await?;
                        (i, p)
                    }
                    Err(first_err) => {
                        let mut recovered: Option<(
                            OnvifClient,
                            DeviceInfo,
                            (String, String, String),
                        )> = None;

                        if cfg.driver == CameraDriver::V380Legacy {
                            if let Ok(dev_id) = cfg.device_id.trim().parse::<u32>() {
                                if let Some(new_ip) = find_camera_ip_exact(dev_id).await {
                                    if new_ip != cfg.ip.trim() {
                                        let port = cfg.parsed_onvif_port().unwrap_or(8899);
                                        let path = if cfg.onvif_path.trim().is_empty() {
                                            "/onvif/device_service"
                                        } else {
                                            cfg.onvif_path.trim()
                                        };
                                        let mut retry = OnvifClient::new_with_path(
                                            &new_ip,
                                            port,
                                            path,
                                            cfg.username.trim(),
                                            &cfg.password,
                                        );
                                        retry.sync_time_offset().await;
                                        if let Ok(info) = retry.get_device_info().await {
                                            recovered = Some((
                                                retry,
                                                info,
                                                (new_ip, port.to_string(), path.to_string()),
                                            ));
                                        }
                                    }
                                }
                            }
                        }

                        if recovered.is_none()
                            && !cfg.serial_number.trim().is_empty()
                            && cfg.serial_number.trim() != "-"
                        {
                            let target_sn = cfg.serial_number.trim();
                            if let Ok(cands) = discover_lan("").await {
                                for cand in cands {
                                    let Some(port) = cand.onvif_port else {
                                        continue;
                                    };
                                    if cand.ip == cfg.ip.trim()
                                        && port.to_string() == cfg.onvif_port.trim()
                                    {
                                        continue;
                                    }
                                    let mut probe = OnvifClient::new_with_path(
                                        &cand.ip,
                                        port,
                                        &cand.onvif_path,
                                        cfg.username.trim(),
                                        &cfg.password,
                                    );
                                    probe.sync_time_offset().await;
                                    if let Ok(info) = probe.get_device_info().await {
                                        if info.serial_number.trim() == target_sn {
                                            recovered = Some((
                                                probe,
                                                info,
                                                (cand.ip, port.to_string(), cand.onvif_path),
                                            ));
                                            break;
                                        }
                                    }
                                }
                            }
                        }

                        if let Some((new_client, new_info, ep)) = recovered {
                            onvif = new_client;
                            resolved_endpoint = Some(ep);
                            onvif.resolve_services().await;
                            let p = onvif.get_profiles().await?;
                            (new_info, p)
                        } else if first_err.to_string().contains("ONVIF Error (") {
                            onvif.resolve_services().await;
                            match onvif.get_profiles().await {
                                Ok(p) => {
                                    skipped_device_info_err = Some(first_err.to_string());
                                    let fallback_info = DeviceInfo {
                                        manufacturer: "-".to_string(),
                                        model: "-".to_string(),
                                        firmware: "-".to_string(),
                                        serial_number: "-".to_string(),
                                        hardware_id: "-".to_string(),
                                    };
                                    (fallback_info, p)
                                }
                                Err(_) => return Err(first_err),
                            }
                        } else {
                            return Err(first_err);
                        }
                    }
                };

                let active_profile = if !cfg.profile_token.trim().is_empty()
                    && profiles.contains(&cfg.profile_token.trim().to_string())
                {
                    cfg.profile_token.trim().to_string()
                } else {
                    profiles
                        .first()
                        .cloned()
                        .context("Kamera tidak mengembalikan ProfileToken")?
                };

                let video_source = if !cfg.video_source_token.trim().is_empty() {
                    cfg.video_source_token.trim().to_string()
                } else {
                    onvif
                        .get_video_source_token()
                        .await
                        .unwrap_or_else(|_| "V_SRC_000".to_string())
                };

                let stream_uri = onvif.get_stream_uri(&active_profile).await.unwrap_or_default();
                let snapshot_uri = onvif
                    .get_snapshot_uri(&active_profile)
                    .await
                    .unwrap_or_default();

                let imaging = if onvif.capabilities.has_imaging {
                    match onvif.get_imaging_settings(&video_source).await {
                        Ok(img) => img,
                        Err(_) => {
                            onvif.capabilities.has_imaging = false;
                            ImagingInfo::default()
                        }
                    }
                } else {
                    ImagingInfo::default()
                };

                let presets = if onvif.capabilities.has_ptz {
                    match onvif.get_presets(&active_profile).await {
                        Ok(list) => {
                            onvif.capabilities.has_presets = true;
                            list
                        }
                        Err(_) => {
                            onvif.capabilities.has_presets = false;
                            Vec::new()
                        }
                    }
                } else {
                    Vec::new()
                };

                if let Some(err_txt) = skipped_device_info_err {
                    let _ = tx.send(UiEvent::Log(format!(
                        "GetDeviceInformation dilewati, lanjut via GetProfiles: {}",
                        err_txt
                    )));
                }

                let _ = tx.send(UiEvent::Connected {
                    info,
                    profiles,
                    video_source,
                    stream_uri,
                    snapshot_uri,
                    imaging,
                    presets,
                    capabilities: onvif.capabilities,
                    resolved_endpoint,
                });
                Ok(())
            }
            .await;

            if let Err(e) = res {
                let _ = tx.send(UiEvent::Log(format!("Gagal terhubung: {}", e)));
            }
            ctx.request_repaint();
        });
    }
