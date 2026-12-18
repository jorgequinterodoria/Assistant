//! Estado global compartido entre comandos y hilos de trabajo.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc::UnboundedSender;

use crate::audio::pipeline::Pipeline;
use crate::config::AppConfig;
use crate::llm_client::LlmRequest;
use crate::prompts::{ChatTurn, MAX_HISTORY_TURNS};

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub history: Mutex<VecDeque<ChatTurn>>,
    /// Sesión de audio activa (None si está detenida).
    pub session: Mutex<Option<Pipeline>>,
    pub paused: Arc<AtomicBool>,
    pub llm_tx: UnboundedSender<LlmRequest>,
    /// Token de cancelación de la generación en curso.
    pub cancel: Mutex<Option<Arc<AtomicBool>>>,
    /// Ruta del modelo Silero VAD (si existe en disco).
    pub silero_model: Option<PathBuf>,
    segments: AtomicU64,
}

impl AppState {
    pub fn new(config: AppConfig, llm_tx: UnboundedSender<LlmRequest>, silero_model: Option<PathBuf>) -> Self {
        Self {
            config: Mutex::new(config),
            history: Mutex::new(VecDeque::new()),
            session: Mutex::new(None),
            paused: Arc::new(AtomicBool::new(false)),
            llm_tx,
            cancel: Mutex::new(None),
            silero_model,
            segments: AtomicU64::new(1),
        }
    }

    pub fn next_segment_id(&self) -> String {
        format!("seg-{}", self.segments.fetch_add(1, Ordering::SeqCst))
    }

    pub fn config_snapshot(&self) -> AppConfig {
        self.config.lock().expect("config mutex envenenado").clone()
    }

    pub fn history_snapshot(&self) -> Vec<ChatTurn> {
        self.history
            .lock()
            .expect("history mutex envenenado")
            .iter()
            .cloned()
            .collect()
    }

    pub fn push_history(&self, turn: ChatTurn) {
        let mut history = self.history.lock().expect("history mutex envenenado");
        history.push_back(turn);
        while history.len() > MAX_HISTORY_TURNS {
            history.pop_front();
        }
    }

    pub fn clear_history(&self) {
        self.history.lock().expect("history mutex envenenado").clear();
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }
}
