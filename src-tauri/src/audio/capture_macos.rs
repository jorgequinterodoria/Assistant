//! Captura del audio del sistema en macOS mediante **ScreenCaptureKit**, sin
//! necesidad de drivers virtuales (BlackHole, Loopback, etc.).
//!
//! Captura el *tap* de audio del sistema completo (lo que reproducen Zoom, Meet,
//! Teams, el navegador, etc.), con independencia del dispositivo de salida
//! (altavoces, diadema USB, etc.). No se graba video.
//!
//! Requisitos:
//! - macOS 13 Ventura o superior.
//! - Permiso de "Grabación de pantalla" para la app (Ajustes > Privacidad y Seguridad).

use anyhow::{anyhow, Result};
use core_media_rs::cm_sample_buffer::CMSampleBuffer;
use crossbeam_channel::{Receiver, Sender};
use screencapturekit::{
    shareable_content::SCShareableContent,
    stream::{
        configuration::SCStreamConfiguration, content_filter::SCContentFilter,
        output_trait::SCStreamOutputTrait, output_type::SCStreamOutputType, SCStream,
    },
};

use super::capture::RawChunk;

/// Frecuencia solicitada a ScreenCaptureKit antes del resampleo a 16 kHz.
const CAPTURE_SAMPLE_RATE: u32 = 48_000;
const CAPTURE_CHANNELS: u8 = 2;

pub fn run(tx: Sender<RawChunk>, stop_rx: Receiver<()>) -> Result<()> {
    let content = SCShareableContent::get().map_err(|e| anyhow!("SCShareableContent: {e:?}"))?;
    let display = content
        .displays()
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("no se encontró ninguna pantalla para ScreenCaptureKit"))?;

    // El filtro necesita una pantalla, aunque solo capturamos audio.
    let filter = SCContentFilter::new().with_display_excluding_windows(&display, &[]);

    let config = SCStreamConfiguration::new()
        .set_captures_audio(true)
        .and_then(|c| c.set_sample_rate(CAPTURE_SAMPLE_RATE))
        .and_then(|c| c.set_channel_count(CAPTURE_CHANNELS))
        .map_err(|e| anyhow!("configurando ScreenCaptureKit: {e:?}"))?;

    let mut stream = SCStream::new(&filter, &config);
    stream.add_output_handler(AudioHandler { tx: tx.clone() }, SCStreamOutputType::Audio);

    stream.start_capture().map_err(|e| anyhow!("start_capture: {e:?}"))?;
    log::info!("ScreenCaptureKit capturando audio del sistema a {CAPTURE_SAMPLE_RATE} Hz");

    // Bloquea el hilo hasta que se solicite detener (mantiene el stream vivo).
    let _ = stop_rx.recv();
    let _ = stream.stop_capture();
    Ok(())
}

struct AudioHandler {
    tx: Sender<RawChunk>,
}

impl SCStreamOutputTrait for AudioHandler {
    fn did_output_sample_buffer(&self, sample_buffer: CMSampleBuffer, of_type: SCStreamOutputType) {
        if of_type != SCStreamOutputType::Audio {
            return;
        }
        if let Some((samples, channels)) = extract_audio(&sample_buffer) {
            let _ = self.tx.try_send(RawChunk {
                samples,
                channels,
                sample_rate: CAPTURE_SAMPLE_RATE,
            });
        }
    }
}

/// Convierte el `CMSampleBuffer` de audio (Float32) a muestras intercaladas f32.
///
/// ScreenCaptureKit puede entregar el audio **intercalado** (un buffer con N
/// canales) o **planar** (un buffer por canal); se cubren ambos casos.
fn extract_audio(sample_buffer: &CMSampleBuffer) -> Option<(Vec<f32>, u16)> {
    let list = sample_buffer.get_audio_buffer_list().ok()?;
    let count = list.num_buffers();
    if count == 0 {
        return None;
    }

    let mut per_buffer: Vec<Vec<f32>> = Vec::with_capacity(count);
    let mut first_channels = 1usize;
    for i in 0..count {
        let buffer = list.get(i)?;
        if i == 0 {
            first_channels = buffer.number_channels.max(1) as usize;
        }
        per_buffer.push(f32_samples(buffer.data()));
    }

    if count == 1 {
        // Intercalado: `number_channels` canales dentro de un solo buffer.
        return Some((per_buffer.into_iter().next()?, first_channels as u16));
    }

    // Planar: un buffer por canal. Intercala para el resampler.
    let channels = count as u16;
    let frames = per_buffer.iter().map(Vec::len).min().unwrap_or(0);
    let mut interleaved = Vec::with_capacity(frames * count);
    for f in 0..frames {
        for buffer in &per_buffer {
            interleaved.push(buffer[f]);
        }
    }
    Some((interleaved, channels))
}

fn f32_samples(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|raw| f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]))
        .collect()
}
