//! Voice Activity Detection (VAD) + detector de fin de turno.
//!
//! - `SileroVad`: modelo Silero VAD (ONNX) ejecutado sobre ONNX Runtime (`ort`).
//!   Habilitado por defecto con la feature `silero-vad`.
//! - `EnergyVad`: fallback sin dependencias nativas, basado en energía + piso de
//!   ruido adaptativo. Se usa si el modelo ONNX no está configurado.
//!
//! Sobre ambos se construye `TurnDetector`, que acumula audio mientras el
//! entrevistador habla y cierra el turno tras `silence_ms` de silencio sostenido.

use std::path::Path;

/// Frecuencia de trabajo del pipeline.
pub const SAMPLE_RATE: u32 = 16_000;

pub trait Vad: Send {
    fn frame_size(&self) -> usize;
    fn reset(&mut self);
    /// Probabilidad de voz en [0,1] para un frame del tamaño `frame_size`.
    fn probability(&mut self, frame: &[f32]) -> f32;
}

/* ------------------------------- EnergyVad ------------------------------- */

pub struct EnergyVad {
    noise: f32,
}

impl EnergyVad {
    pub fn new() -> Self {
        Self { noise: 0.006 }
    }
}

impl Default for EnergyVad {
    fn default() -> Self {
        Self::new()
    }
}

impl Vad for EnergyVad {
    fn frame_size(&self) -> usize {
        512
    }

    fn reset(&mut self) {
        self.noise = 0.006;
    }

    fn probability(&mut self, frame: &[f32]) -> f32 {
        if frame.is_empty() {
            return 0.0;
        }
        let rms = (frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32).sqrt();
        // Adapta el piso de ruido solo cuando el nivel es bajo (silencio).
        if rms < self.noise * 2.0 {
            self.noise = 0.98 * self.noise + 0.02 * rms.max(1e-4);
        }
        let snr = rms / (self.noise + 1e-6);
        ((snr - 1.5) / 6.5).clamp(0.0, 1.0)
    }
}

/* ------------------------------- SileroVad ------------------------------- */

#[cfg(feature = "silero-vad")]
mod silero {
    use super::{Vad, SAMPLE_RATE};
    use anyhow::{anyhow, Result};
    use ort::environment::Environment;
    use ort::session::builder::GraphOptimizationLevel;
    use ort::session::Session;
    use ort::value::Tensor;
    use std::path::Path;

    const FRAME_SIZE: usize = 512; // Silero VAD v5: ventanas de 512 muestras @16 kHz
    const STATE_DIM: usize = 128;
    const STATE_LEN: usize = 2 * STATE_DIM; // [2, 1, 128] aplanado

    pub struct SileroVad {
        // `session` se declara antes de `_env` para que se libere primero.
        session: Session,
        _env: Environment,
        state: Vec<f32>, // [2, 1, 128] aplanado
    }

    impl SileroVad {
        pub fn new(path: &Path) -> Result<Self> {
            let env = ort::init()
                .build()
                .map_err(|e| anyhow!("inicializando ONNX Runtime: {e}"))?;

            let session = Session::builder(&env)
                .map_err(|e| anyhow!("creando session builder de ONNX: {e}"))?
                .with_optimization_level(GraphOptimizationLevel::Level3)
                .map_err(|e| anyhow!("configurando optimización ONNX: {e}"))?
                .with_intra_threads(1)
                .map_err(|e| anyhow!("configurando hilos ONNX: {e}"))?
                .commit_from_file(path)
                .map_err(|e| anyhow!("cargando modelo Silero VAD {}: {e}", path.display()))?;

            Ok(Self {
                session,
                _env: env,
                state: vec![0.0; STATE_LEN],
            })
        }

        /// Ejecuta un frame de silencio para comprobar que el modelo responde.
        /// Detecta modelos incompatibles (p. ej. Silero v4 con entradas `h`/`c`)
        /// que, de otro modo, fallarían en cada frame y nunca detectarían voz.
        pub fn validate(&mut self) -> bool {
            let silence = [0.0f32; FRAME_SIZE];
            let ok = self.run_frame(&silence).is_ok();
            self.state.iter_mut().for_each(|s| *s = 0.0);
            ok
        }

        fn run_frame(&mut self, frame: &[f32]) -> ort::Result<f32> {
            let input = Tensor::from_array(([1usize, FRAME_SIZE], frame.to_vec()))?;
            let state = Tensor::from_array(([2usize, 1usize, STATE_DIM], self.state.clone()))?;
            let sr = Tensor::from_array(((), vec![SAMPLE_RATE as i64]))?;

            let outputs = self.session.run(ort::inputs![
                "input" => input,
                "state" => state,
                "sr" => sr,
            ])?;

            let (_, prob) = outputs["output"].try_extract_tensor::<f32>()?;
            let prob = prob.first().copied().unwrap_or(0.0);
            let (_, new_state) = outputs["stateN"].try_extract_tensor::<f32>()?;
            let new_state: Vec<f32> = new_state.to_vec();

            if new_state.len() == self.state.len() {
                self.state.copy_from_slice(&new_state);
            }
            Ok(prob)
        }
    }

    impl Vad for SileroVad {
        fn frame_size(&self) -> usize {
            FRAME_SIZE
        }

        fn reset(&mut self) {
            self.state.iter_mut().for_each(|s| *s = 0.0);
        }

        fn probability(&mut self, frame: &[f32]) -> f32 {
            if frame.len() != FRAME_SIZE {
                return 0.0;
            }
            match self.run_frame(frame) {
                Ok(p) => p.clamp(0.0, 1.0),
                Err(e) => {
                    log::error!("Silero VAD falló en un frame: {e}");
                    0.0
                }
            }
        }
    }
}

#[cfg(feature = "silero-vad")]
pub use silero::SileroVad;

/// Crea el mejor VAD disponible: Silero si hay modelo, si no EnergyVad.
pub fn create_vad(silero_model: Option<&Path>) -> Box<dyn Vad> {
    #[cfg(feature = "silero-vad")]
    {
        if let Some(path) = silero_model {
            if path.exists() {
                match SileroVad::new(path) {
                    Ok(mut v) => {
                        if v.validate() {
                            log::info!("Silero VAD cargado desde {}", path.display());
                            return Box::new(v);
                        }
                        log::warn!(
                            "El modelo Silero VAD no respondió a un frame de prueba (¿versión incompatible?); usando VAD por energía"
                        );
                    }
                    Err(e) => log::warn!(
                        "No se pudo cargar Silero VAD ({e}); usando VAD por energía"
                    ),
                }
            } else {
                log::warn!(
                    "Modelo Silero no encontrado en {}; usando VAD por energía",
                    path.display()
                );
            }
        }
    }
    #[cfg(not(feature = "silero-vad"))]
    let _ = silero_model;

    log::info!("Usando VAD por energía");
    Box::new(EnergyVad::new())
}

/* ------------------------------ TurnDetector ----------------------------- */

#[derive(Debug)]
pub enum TurnEvent {
    SpeechStarted,
    /// Turno completo listo para transcribir (audio 16 kHz mono).
    TurnFinished(Vec<f32>),
}

pub struct TurnDetector {
    vad: Box<dyn Vad>,
    threshold: f32,
    frame_size: usize,
    silence_frames_for_end: usize,
    min_speech_frames: usize,
    min_turn_samples: usize,
    max_turn_samples: usize,

    /// Muestras pendientes para completar un frame.
    pending: Vec<f32>,
    /// Audio reciente previo al inicio de voz (pre-roll).
    preroll: Vec<f32>,
    preroll_capacity: usize,

    active: bool,
    speech_frames: usize,
    silence_frames: usize,
    segment: Vec<f32>,
}

impl TurnDetector {
    /// `silence_ms`: silencio sostenido para cerrar el turno (800-1500 recomendado).
    pub fn new(vad: Box<dyn Vad>, threshold: f32, silence_ms: u32) -> Self {
        let frame_size = vad.frame_size();
        let frame_ms = frame_size as f32 * 1000.0 / SAMPLE_RATE as f32;
        let silence_ms = silence_ms.clamp(300, 4000);
        Self {
            vad,
            threshold: threshold.clamp(0.05, 0.95),
            frame_size,
            silence_frames_for_end: ((silence_ms as f32 / frame_ms).ceil() as usize).max(1),
            min_speech_frames: 3,
            min_turn_samples: (SAMPLE_RATE as usize) * 4 / 10, // 400 ms
            max_turn_samples: (SAMPLE_RATE as usize) * 25,     // 25 s (ventana de Whisper)
            pending: Vec::new(),
            preroll: Vec::new(),
            preroll_capacity: (SAMPLE_RATE as usize) * 3 / 10, // 300 ms
            active: false,
            speech_frames: 0,
            silence_frames: 0,
            segment: Vec::new(),
        }
    }

    /// Alimenta muestras a 16 kHz mono y devuelve los eventos detectados.
    pub fn push(&mut self, samples: &[f32]) -> Vec<TurnEvent> {
        let mut events = Vec::new();
        self.pending.extend_from_slice(samples);

        while self.pending.len() >= self.frame_size {
            let frame: Vec<f32> = self.pending.drain(..self.frame_size).collect();
            self.handle_frame(&frame, &mut events);
        }
        events
    }

    /// Fuerza el cierre del turno actual (Alt+Space). Si no hay voz activa,
    /// devuelve el pre-roll reciente si tiene energía suficiente.
    pub fn flush(&mut self) -> Option<Vec<f32>> {
        if self.active && self.segment.len() >= self.min_turn_samples {
            let audio = self.finish_segment();
            return Some(audio);
        }
        self.active = false;
        self.speech_frames = 0;
        self.silence_frames = 0;
        self.segment.clear();

        if self.preroll.len() >= self.min_turn_samples {
            return Some(std::mem::take(&mut self.preroll));
        }
        None
    }

    fn handle_frame(&mut self, frame: &[f32], events: &mut Vec<TurnEvent>) {
        let prob = self.vad.probability(frame);
        let is_speech = prob >= self.threshold;

        if is_speech {
            self.silence_frames = 0;
            self.speech_frames += 1;
            if !self.active {
                if self.speech_frames >= self.min_speech_frames {
                    self.active = true;
                    // Incluye el pre-roll para no cortar el inicio de la palabra.
                    self.segment.clear();
                    self.segment.extend_from_slice(&self.preroll);
                    self.segment.extend_from_slice(frame);
                    events.push(TurnEvent::SpeechStarted);
                } else {
                    push_limited(&mut self.preroll, frame, self.preroll_capacity);
                }
            } else {
                self.segment.extend_from_slice(frame);
                // Turnos muy largos se cierran para no exceder la ventana de Whisper.
                if self.segment.len() >= self.max_turn_samples {
                    let audio = self.finish_segment();
                    events.push(TurnEvent::TurnFinished(audio));
                }
            }
        } else {
            self.speech_frames = 0;
            if self.active {
                self.silence_frames += 1;
                self.segment.extend_from_slice(frame);
                if self.silence_frames >= self.silence_frames_for_end {
                    let audio = self.finish_segment();
                    if audio.len() >= self.min_turn_samples {
                        events.push(TurnEvent::TurnFinished(audio));
                    }
                }
            } else {
                push_limited(&mut self.preroll, frame, self.preroll_capacity);
            }
        }
    }

    fn finish_segment(&mut self) -> Vec<f32> {
        let tail_keep = (SAMPLE_RATE as usize) * 150 / 1000; // conserva 150 ms de cola
        let trim = self.silence_frames * self.frame_size;
        let keep = self.segment.len().saturating_sub(trim.saturating_sub(tail_keep));
        let audio: Vec<f32> = self.segment.drain(..keep).collect();

        self.active = false;
        self.speech_frames = 0;
        self.silence_frames = 0;
        self.segment.clear();
        self.preroll.clear();
        self.vad.reset();
        audio
    }
}

fn push_limited(buf: &mut Vec<f32>, frame: &[f32], capacity: usize) {
    if frame.len() >= capacity {
        buf.clear();
        buf.extend_from_slice(&frame[frame.len() - capacity..]);
        return;
    }
    let overflow = (buf.len() + frame.len()).saturating_sub(capacity);
    if overflow > 0 {
        buf.drain(..overflow);
    }
    buf.extend_from_slice(frame);
}
