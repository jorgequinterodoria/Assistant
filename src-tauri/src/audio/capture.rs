//! Captura de audio multi-fuente.
//!
//! * **Dispositivo de entrada** (micrófono o dispositivo virtual tipo BlackHole /
//!   VB-Cable): implementado con `cpal` y disponible en macOS, Windows y Linux.
//! * **Audio del sistema (loopback)**:
//!   - macOS: ScreenCaptureKit (módulo `capture_macos`), sin drivers virtuales.
//!   - Windows/Linux: se usa un dispositivo de entrada seleccionado por el usuario,
//!     ya que el loopback nativo WASAPI/PulseAudio no está implementado todavía.
//!
//! El callback de cpal NUNCA debe bloquear: se envían bloques con `try_send`.

use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Receiver, Sender};
use serde::Serialize;
use tauri::AppHandle;

use crate::config::AudioConfig;
use crate::events::{self, PipelineState};

#[derive(Clone, Debug, Serialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Clone, Debug)]
pub struct RawChunk {
    pub samples: Vec<f32>,
    pub channels: u16,
    pub sample_rate: u32,
}

/// Enumera los dispositivos de entrada disponibles (micrófonos + virtuales).
pub fn list_devices() -> Result<Vec<DeviceInfo>> {
    let host = cpal::default_host();
    let default_name = host.default_input_device().and_then(|d| d.name().ok());

    let mut devices = Vec::new();
    for device in host.input_devices().context("enumerando dispositivos de entrada")? {
        let name = device.name().unwrap_or_else(|_| "Desconocido".into());
        devices.push(DeviceInfo {
            id: name.clone(),
            is_default: default_name.as_deref() == Some(name.as_str()),
            name,
        });
    }
    Ok(devices)
}

/// Arranca la captura en un hilo dedicado y devuelve su handle.
///
/// El hilo permanece vivo hasta que se envía `()` por `stop_rx` o se cierra el canal.
pub fn spawn_capture(
    cfg: &AudioConfig,
    tx: Sender<RawChunk>,
    stop_rx: Receiver<()>,
    app: AppHandle,
) -> Result<std::thread::JoinHandle<()>> {
    let cfg = cfg.clone();

    #[cfg(target_os = "macos")]
    if cfg.source == "system" {
        return Ok(std::thread::spawn(move || {
            if let Err(e) = super::capture_macos::run(tx, stop_rx) {
                log::error!("Captura de audio del sistema (ScreenCaptureKit) falló: {e:#}");
                events::emit_status(
                    &app,
                    PipelineState::Error,
                    Some(format!("Captura de audio del sistema falló: {e:#}")),
                );
            }
        }));
    }

    Ok(std::thread::spawn(move || {
        if let Err(e) = run_input_device(&cfg, tx, stop_rx) {
            log::error!("Captura de audio falló: {e:#}");
            events::emit_status(
                &app,
                PipelineState::Error,
                Some(format!("Captura de audio falló: {e:#}")),
            );
        }
    }))
}

fn run_input_device(cfg: &AudioConfig, tx: Sender<RawChunk>, stop_rx: Receiver<()>) -> Result<()> {
    let host = cpal::default_host();

    let device = match cfg.input_device.as_deref() {
        Some(name) if !name.is_empty() => host
            .input_devices()?
            .find(|d| d.name().ok().as_deref() == Some(name))
            .ok_or_else(|| anyhow!("dispositivo de entrada '{name}' no encontrado"))?,
        _ => host
            .default_input_device()
            .ok_or_else(|| anyhow!("no hay dispositivo de entrada por defecto"))?,
    };

    let supported = device.default_input_config().context("config de entrada por defecto")?;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let channels = config.channels;
    let sample_rate = config.sample_rate.0;

    let err_fn = |e| log::error!("Error en el stream de audio: {e}");

    let stream = match sample_format {
        cpal::SampleFormat::F32 => {
            let tx = tx.clone();
            device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    let _ = tx.try_send(RawChunk {
                        samples: data.to_vec(),
                        channels,
                        sample_rate,
                    });
                },
                err_fn,
                None,
            )?
        }
        cpal::SampleFormat::I16 => {
            let tx = tx.clone();
            device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    let samples = data.iter().map(|&v| v as f32 / 32768.0).collect();
                    let _ = tx.try_send(RawChunk { samples, channels, sample_rate });
                },
                err_fn,
                None,
            )?
        }
        cpal::SampleFormat::U16 => {
            let tx = tx.clone();
            device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    let samples =
                        data.iter().map(|&v| (v as f32 - 32768.0) / 32768.0).collect();
                    let _ = tx.try_send(RawChunk { samples, channels, sample_rate });
                },
                err_fn,
                None,
            )?
        }
        other => return Err(anyhow!("formato de muestra no soportado: {other:?}")),
    };

    stream.play().context("iniciando el stream de entrada")?;
    log::info!(
        "Capturando '{}' a {sample_rate} Hz / {channels} canal(es)",
        cfg.input_device.as_deref().unwrap_or("dispositivo por defecto")
    );

    // Bloquea el hilo hasta que se solicite detener (así el Stream no se destruye).
    let _ = stop_rx.recv();
    drop(stream);
    Ok(())
}
