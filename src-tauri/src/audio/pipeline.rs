//! Orquestación del pipeline de audio en hilos dedicados:
//!
//! ```text
//!  [captura cpal / ScreenCaptureKit]  --RawChunk-->  [hilo features]
//!    resampleo 16 kHz mono -> VAD -> detector de turno
//!                                     --Vec<f32>-->  [hilo STT / whisper-rs]
//!                                                        --transcript--> eventos
//! ```
//!
//! El cpal `Stream` no es `Send`: se crea, se ejecuta y se destruye dentro de su
//! propio hilo (`capture::spawn_capture`).

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::Result;
use crossbeam_channel::{bounded, Receiver, Sender};
use tauri::AppHandle;

use crate::config::AudioConfig;
use crate::events::{self, PipelineState};
use crate::state::AppState;

use super::capture::{self, RawChunk};
use super::resampler::Resampler;
use super::stt::WhisperEngine;
use super::vad::{self, TurnDetector, TurnEvent};

/// Mensajes de control enviados desde los comandos al hilo de features.
pub enum ControlMsg {
    Stop,
    Flush,
}

pub struct Pipeline {
    ctrl_tx: Sender<ControlMsg>,
    handles: Vec<JoinHandle<()>>,
    paused: Arc<std::sync::atomic::AtomicBool>,
}

impl Pipeline {
    pub fn stop(self) {
        let _ = self.ctrl_tx.send(ControlMsg::Stop);
        for handle in self.handles {
            let _ = handle.join();
        }
    }

    /// Fuerza el envío del buffer actual a Whisper (Alt+Space).
    pub fn flush(&self) {
        let _ = self.ctrl_tx.send(ControlMsg::Flush);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::SeqCst);
    }
}

pub fn start(app: AppHandle, state: Arc<AppState>, cfg: AudioConfig) -> Result<Pipeline> {
    let (raw_tx, raw_rx) = bounded::<RawChunk>(64);
    let (seg_tx, seg_rx) = bounded::<Vec<f32>>(8);
    let (ctrl_tx, ctrl_rx) = bounded::<ControlMsg>(16);
    let (cap_stop_tx, cap_stop_rx) = bounded::<()>(1);

    let paused = state.paused.clone();

    let capture_handle = capture::spawn_capture(&cfg, raw_tx, cap_stop_rx, app.clone())?;

    let app_features = app.clone();
    let paused_features = paused.clone();
    let ctrl_features = ctrl_rx.clone();
    let cfg_features = cfg.clone();
    let silero = state.silero_model.clone();
    let features_handle = std::thread::spawn(move || {
        features_loop(
            app_features,
            cfg_features,
            raw_rx,
            ctrl_features,
            seg_tx,
            paused_features,
            cap_stop_tx,
            silero,
        );
    });

    let app_stt = app.clone();
    let state_stt = state.clone();
    let stt_handle = std::thread::spawn(move || {
        stt_loop(app_stt, state_stt, seg_rx);
    });

    events::emit_status(
        &app,
        if state.is_paused() { PipelineState::Paused } else { PipelineState::Listening },
        None,
    );

    Ok(Pipeline {
        ctrl_tx,
        handles: vec![capture_handle, features_handle, stt_handle],
        paused,
    })
}

#[allow(clippy::too_many_arguments)]
fn features_loop(
    app: AppHandle,
    cfg: AudioConfig,
    raw_rx: Receiver<RawChunk>,
    ctrl_rx: Receiver<ControlMsg>,
    seg_tx: Sender<Vec<f32>>,
    paused: Arc<std::sync::atomic::AtomicBool>,
    cap_stop_tx: Sender<()>,
    silero_model: Option<std::path::PathBuf>,
) {
    let mut resampler: Option<Resampler> = None;
    let mut detector: Option<TurnDetector> = None;
    let mut last_level = Instant::now();

    loop {
        crossbeam_channel::select! {
            recv(ctrl_rx) -> msg => match msg {
                Ok(ControlMsg::Stop) | Err(_) => {
                    let _ = cap_stop_tx.send(());
                    break;
                }
                Ok(ControlMsg::Flush) => {
                    if let Some(det) = detector.as_mut() {
                        if let Some(segment) = det.flush() {
                            if seg_tx.send(segment).is_ok() {
                                events::emit_status(&app, PipelineState::Transcribing, None);
                            }
                        }
                    }
                }
            },
            recv(raw_rx) -> chunk => match chunk {
                Ok(chunk) => {
                    if paused.load(Ordering::SeqCst) {
                        continue;
                    }
                    let rs = resampler.get_or_insert_with(|| Resampler::new(chunk.sample_rate));
                    let det = detector.get_or_insert_with(|| {
                        let v = vad::create_vad(silero_model.as_deref());
                        TurnDetector::new(v, cfg.vad_threshold, cfg.vad_silence_ms)
                    });

                    let mono = rs.process(&chunk.samples, chunk.channels);
                    if mono.is_empty() {
                        continue;
                    }

                    if last_level.elapsed() >= Duration::from_millis(100) {
                        let rms =
                            (mono.iter().map(|s| s * s).sum::<f32>() / mono.len() as f32).sqrt();
                        events::emit_audio_level(&app, (rms * 6.0).min(1.0));
                        last_level = Instant::now();
                    }

                    for event in det.push(&mono) {
                        match event {
                            TurnEvent::SpeechStarted => {
                                events::emit_status(&app, PipelineState::Listening, None);
                            }
                            TurnEvent::TurnFinished(segment) => {
                                if seg_tx.send(segment).is_ok() {
                                    events::emit_status(&app, PipelineState::Transcribing, None);
                                }
                            }
                        }
                    }
                }
                Err(_) => break,
            },
        }
    }

    log::info!("Hilo de features finalizado");
}

fn stt_loop(app: AppHandle, state: Arc<AppState>, seg_rx: Receiver<Vec<f32>>) {
    let mut engine: Option<WhisperEngine> = None;

    for segment in seg_rx.iter() {
        let audio = state.config_snapshot().audio;

        if audio.whisper_model_path.trim().is_empty() {
            events::emit_status(
                &app,
                PipelineState::Error,
                Some("Configura la ruta del modelo Whisper (.bin) en Ajustes".into()),
            );
            continue;
        }

        let needs_load = engine
            .as_ref()
            .map(|e| e.needs_reload(&audio.whisper_model_path, &audio.whisper_language, audio.whisper_threads))
            .unwrap_or(true);

        if needs_load {
            match WhisperEngine::load(
                &audio.whisper_model_path,
                &audio.whisper_language,
                audio.whisper_threads,
            ) {
                Ok(e) => engine = Some(e),
                Err(err) => {
                    events::emit_status(
                        &app,
                        PipelineState::Error,
                        Some(format!("No se pudo cargar Whisper: {err:#}")),
                    );
                    continue;
                }
            }
        }

        let Some(engine_ref) = engine.as_ref() else { continue };
        let seconds = segment.len() as f32 / vad::SAMPLE_RATE as f32;
        log::info!("Transcribiendo turno de {seconds:.1}s");

        match engine_ref.transcribe(&segment) {
            Ok(result) => {
                if result.text.trim().is_empty() {
                    log::info!("Transcripción vacía; se ignora el turno");
                    events::emit_status(&app, PipelineState::Listening, None);
                    continue;
                }
                let segment_id = state.next_segment_id();
                events::emit_transcript(
                    &app,
                    events::TranscriptPayload {
                        segment_id: segment_id.clone(),
                        text: result.text.clone(),
                        language: result.language.clone(),
                        is_final: true,
                    },
                );
                let _ = state.llm_tx.send(crate::llm_client::LlmRequest {
                    segment_id,
                    question: result.text,
                });
            }
            Err(err) => {
                events::emit_status(
                    &app,
                    PipelineState::Error,
                    Some(format!("Error de transcripción: {err:#}")),
                );
            }
        }
    }

    log::info!("Hilo de STT finalizado");
}
