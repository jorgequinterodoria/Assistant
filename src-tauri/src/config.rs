//! Configuración de la aplicación: estructura, valores por defecto y persistencia
//! en JSON dentro de `app_data_dir` (equivalente al contrato de `src/types.ts`).

use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const CONFIG_FILE: &str = "config.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmConfig {
    /// "gemini" | "groq" | "openrouter" | "ollama" | "custom"
    pub provider: String,
    pub base_url: String,
    pub api_key: String,
    pub model: String,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            provider: "gemini".into(),
            base_url: "https://generativelanguage.googleapis.com".into(),
            api_key: String::new(),
            model: "gemini-2.5-flash".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioConfig {
    /// "system" (loopback) | "input" (micrófono o dispositivo virtual como BlackHole)
    pub source: String,
    pub input_device: Option<String>,
    /// Silencio sostenido en ms para cerrar el turno (800-1500).
    pub vad_silence_ms: u32,
    /// Umbral de probabilidad de voz 0..1.
    pub vad_threshold: f32,
    pub whisper_model_path: String,
    /// "auto" para detección automática de idioma.
    pub whisper_language: String,
    pub whisper_threads: i32,
}

impl Default for AudioConfig {
    fn default() -> Self {
        let source = if cfg!(target_os = "macos") { "system" } else { "input" };
        Self {
            source: source.into(),
            input_device: None,
            vad_silence_ms: 1000,
            vad_threshold: 0.5,
            whisper_model_path: String::new(),
            whisper_language: "auto".into(),
            whisper_threads: 4,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    pub cv: String,
    pub job_description: String,
    pub extra_instructions: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayConfig {
    pub opacity: f64,
    pub font_scale: f64,
}

impl Default for OverlayConfig {
    fn default() -> Self {
        Self { opacity: 0.85, font_scale: 1.0 }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub llm: LlmConfig,
    pub audio: AudioConfig,
    pub profile: ProfileConfig,
    pub overlay: OverlayConfig,
}

pub fn config_path(app: &AppHandle) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .context("no se pudo resolver app_data_dir")?;
    std::fs::create_dir_all(&dir).ok();
    Ok(dir.join(CONFIG_FILE))
}

pub fn load(app: &AppHandle) -> AppConfig {
    let Ok(path) = config_path(app) else {
        return AppConfig::default();
    };
    match std::fs::read_to_string(&path) {
        Ok(raw) => normalize(serde_json::from_str::<AppConfig>(&raw).unwrap_or_else(|e| {
            log::warn!("config.json inválido ({e}); se usan valores por defecto");
            AppConfig::default()
        })),
        Err(_) => AppConfig::default(),
    }
}

pub fn save(app: &AppHandle, cfg: &AppConfig) -> Result<()> {
    let path = config_path(app)?;
    let raw = serde_json::to_string_pretty(cfg).context("serializando configuración")?;
    std::fs::write(&path, raw).with_context(|| format!("escribiendo {}", path.display()))?;
    Ok(())
}

pub fn normalize(mut cfg: AppConfig) -> AppConfig {
    cfg.llm.provider = match cfg.llm.provider.trim().to_ascii_lowercase().as_str() {
        "gemini" => "gemini".into(),
        "groq" => "groq".into(),
        "openrouter" => "openrouter".into(),
        "ollama" => "ollama".into(),
        _ => "custom".into(),
    };
    cfg.llm.base_url = cfg.llm.base_url.trim().trim_end_matches('/').to_string();
    cfg.llm.api_key = cfg.llm.api_key.trim().to_string();
    cfg.llm.model = cfg.llm.model.trim().to_string();

    cfg.audio.source = if cfg.audio.source == "input" { "input".into() } else { "system".into() };
    cfg.audio.vad_silence_ms = cfg.audio.vad_silence_ms.clamp(800, 1500);
    cfg.audio.vad_threshold = cfg.audio.vad_threshold.clamp(0.1, 0.9);
    cfg.audio.whisper_threads = cfg.audio.whisper_threads.clamp(1, 16);
    cfg.audio.whisper_language = match cfg.audio.whisper_language.trim().to_ascii_lowercase().as_str() {
        "es" => "es".into(),
        "en" => "en".into(),
        _ => "auto".into(),
    };
    cfg.overlay.opacity = cfg.overlay.opacity.clamp(0.3, 1.0);
    cfg.overlay.font_scale = cfg.overlay.font_scale.clamp(0.8, 1.6);
    cfg
}

/// Directorio por defecto donde el usuario colocará los modelos descargados.
pub fn model_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .context("no se pudo resolver app_data_dir")?
        .join("models");
    std::fs::create_dir_all(&dir).ok();
    Ok(dir)
}
