//! Comandos expuestos al frontend (`invoke`) y acciones compartidas con los
//! atajos de teclado globales.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::audio::capture::{self, DeviceInfo};
use crate::audio::pipeline;
use crate::config::{self, AppConfig, LlmConfig};
use crate::events::{self, PipelineState};
use crate::llm_client::{self, LlmRequest};
use crate::state::AppState;

pub const OVERLAY_LABEL: &str = "overlay";

type SharedState<'a> = State<'a, Arc<AppState>>;

/* ------------------------------- Configuración ---------------------------- */

#[tauri::command]
pub fn get_config(state: SharedState<'_>) -> AppConfig {
    state.config_snapshot()
}

#[tauri::command]
pub fn save_config(app: AppHandle, state: SharedState<'_>, config: AppConfig) -> Result<(), String> {
    let config = config::normalize(config);
    *state.config.lock().map_err(|e| e.to_string())? = config.clone();
    config::save(&app, &config).map_err(|e| format!("{e:#}"))?;
    let _ = app.emit(events::EVT_CONFIG_UPDATED, config);
    Ok(())
}

#[tauri::command]
pub fn reset_config(app: AppHandle, state: SharedState<'_>) -> Result<AppConfig, String> {
    let default = AppConfig::default();
    *state.config.lock().map_err(|e| e.to_string())? = default.clone();
    config::save(&app, &default).map_err(|e| format!("{e:#}"))?;
    let _ = app.emit(events::EVT_CONFIG_UPDATED, default.clone());
    Ok(default)
}

/* ---------------------------------- Audio --------------------------------- */

#[tauri::command]
pub fn list_audio_devices() -> Result<Vec<DeviceInfo>, String> {
    capture::list_devices().map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn start_session(app: AppHandle, state: SharedState<'_>) -> Result<(), String> {
    let mut session = state.session.lock().map_err(|e| e.to_string())?;
    if session.is_some() {
        return Ok(());
    }
    let config = state.config_snapshot().audio;
    let pipeline = pipeline::start(app.clone(), state.inner().clone(), config)
        .map_err(|e| format!("{e:#}"))?;
    *session = Some(pipeline);
    drop(session);

    if let Some(overlay) = app.get_webview_window(OVERLAY_LABEL) {
        let _ = overlay.show();
    }
    Ok(())
}

#[tauri::command]
pub fn stop_session(app: AppHandle, state: SharedState<'_>) -> Result<(), String> {
    let pipeline = state.session.lock().map_err(|e| e.to_string())?.take();
    if let Some(pipeline) = pipeline {
        pipeline.stop();
    }
    state.paused.store(false, Ordering::SeqCst);
    state.clear_history();
    events::emit_status(&app, PipelineState::Idle, None);
    Ok(())
}

#[tauri::command]
pub fn set_paused(app: AppHandle, state: SharedState<'_>, paused: bool) -> Result<(), String> {
    state.paused.store(paused, Ordering::SeqCst);
    if let Some(session) = state.session.lock().map_err(|e| e.to_string())?.as_ref() {
        session.set_paused(paused);
    }
    events::emit_status(
        &app,
        if paused { PipelineState::Paused } else { PipelineState::Listening },
        None,
    );
    Ok(())
}

#[tauri::command]
pub fn flush_transcription(state: SharedState<'_>) -> Result<(), String> {
    if let Some(session) = state.session.lock().map_err(|e| e.to_string())?.as_ref() {
        session.flush();
    }
    Ok(())
}

/* --------------------------------- Overlay -------------------------------- */

#[tauri::command]
pub fn clear_response(app: AppHandle, state: SharedState<'_>) -> Result<(), String> {
    state_cancel(&app);
    state.clear_history();
    events::emit_overlay_clear(&app);
    Ok(())
}

#[tauri::command]
pub fn set_content_protected(app: AppHandle, enabled: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        window.set_content_protected(enabled).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn set_overlay_visible(app: AppHandle, visible: bool) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        if visible {
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
    Ok(())
}

#[tauri::command]
pub fn toggle_overlay(app: AppHandle) -> Result<(), String> {
    action_toggle_overlay(&app);
    Ok(())
}

/* ------------------------------------ LLM --------------------------------- */

#[tauri::command]
pub fn cancel_llm(state: SharedState<'_>) -> Result<(), String> {
    if let Some(token) = state.cancel.lock().map_err(|e| e.to_string())?.as_ref() {
        token.store(true, Ordering::SeqCst);
    }
    Ok(())
}

#[tauri::command]
pub fn ask_llm(app: AppHandle, state: SharedState<'_>, question: String) -> Result<(), String> {
    if question.trim().is_empty() {
        return Ok(());
    }
    let segment_id = state.next_segment_id();
    events::emit_transcript(
        &app,
        events::TranscriptPayload {
            segment_id: segment_id.clone(),
            text: question.trim().to_string(),
            language: "manual".into(),
            is_final: true,
        },
    );
    let _ = state.llm_tx.send(LlmRequest { segment_id, question: question.trim().to_string() });
    Ok(())
}

#[tauri::command]
pub async fn test_llm_connection(
    config: LlmConfig,
) -> Result<serde_json::Value, String> {
    match llm_client::test_connection(&config).await {
        Ok(message) => Ok(serde_json::json!({ "ok": true, "message": message })),
        Err(err) => Ok(serde_json::json!({ "ok": false, "message": format!("{err:#}") })),
    }
}

/* --------------------------------- Modelos -------------------------------- */

#[tauri::command]
pub fn get_model_dir(app: AppHandle) -> Result<String, String> {
    config::model_dir(&app)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn open_model_dir(app: AppHandle) -> Result<(), String> {
    let dir = config::model_dir(&app).map_err(|e| format!("{e:#}"))?;
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

/* --------------------------- Acciones de atajos --------------------------- */

/// Alt+H — Muestra/oculta el HUD sin alterar la captura.
pub fn action_toggle_overlay(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OVERLAY_LABEL) {
        match window.is_visible() {
            Ok(true) => {
                let _ = window.hide();
            }
            _ => {
                let _ = window.show();
            }
        }
    }
}

/// Alt+Space — Fuerza el envío del buffer de audio actual a Whisper.
pub fn action_flush(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let locked = state.session.lock();
    if let Ok(session) = locked {
        if let Some(session) = session.as_ref() {
            session.flush();
        }
    }
}

/// Alt+C — Limpia la respuesta actual del HUD.
pub fn action_clear(app: &AppHandle) {
    state_cancel(app);
    events::emit_overlay_clear(app);
}

/// Alt+M — Pausa/Reanuda la escucha.
pub fn action_toggle_paused(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let paused = !state.paused.load(Ordering::SeqCst);
    state.paused.store(paused, Ordering::SeqCst);
    if let Ok(session) = state.session.lock() {
        if let Some(session) = session.as_ref() {
            session.set_paused(paused);
        }
    }
    events::emit_status(
        app,
        if paused { PipelineState::Paused } else { PipelineState::Listening },
        None,
    );
}

fn state_cancel(app: &AppHandle) {
    let state = app.state::<Arc<AppState>>();
    let locked = state.cancel.lock();
    if let Ok(cancel) = locked {
        if let Some(token) = cancel.as_ref() {
            token.store(true, Ordering::SeqCst);
        }
    }
}
