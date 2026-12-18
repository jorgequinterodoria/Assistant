//! Estructuras de payload de los eventos emitidos al frontend y helpers de emisión.
//! Los nombres de campo se serializan en snake_case para coincidir con `src/types.ts`.

use serde::Serialize;
use tauri::{AppHandle, Emitter};

pub const EVT_PIPELINE_STATUS: &str = "pipeline-status";
pub const EVT_TRANSCRIPT_READY: &str = "transcript-ready";
pub const EVT_LLM_CHUNK: &str = "llm-chunk";
pub const EVT_LLM_DONE: &str = "llm-done";
pub const EVT_LLM_ERROR: &str = "llm-error";
pub const EVT_AUDIO_LEVEL: &str = "audio-level";
pub const EVT_OVERLAY_CLEAR: &str = "overlay-clear";
pub const EVT_CONFIG_UPDATED: &str = "config-updated";

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PipelineState {
    Idle,
    Listening,
    Transcribing,
    Generating,
    Paused,
    Error,
}

#[derive(Clone, Serialize)]
pub struct PipelineStatus {
    pub state: PipelineState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct TranscriptPayload {
    pub segment_id: String,
    pub text: String,
    pub language: String,
    #[serde(rename = "final")]
    pub is_final: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct LlmChunkPayload {
    pub segment_id: String,
    pub delta: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct LlmDonePayload {
    pub segment_id: String,
    pub text: String,
    pub question: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct LlmErrorPayload {
    pub segment_id: String,
    pub message: String,
}

#[derive(Clone, Serialize)]
pub struct AudioLevelPayload {
    pub level: f32,
}

pub fn emit_status(app: &AppHandle, state: PipelineState, detail: Option<String>) {
    let _ = app.emit(EVT_PIPELINE_STATUS, PipelineStatus { state, detail });
}

pub fn emit_transcript(app: &AppHandle, payload: TranscriptPayload) {
    let _ = app.emit(EVT_TRANSCRIPT_READY, payload);
}

pub fn emit_llm_chunk(app: &AppHandle, segment_id: &str, delta: &str) {
    let _ = app.emit(
        EVT_LLM_CHUNK,
        LlmChunkPayload { segment_id: segment_id.to_string(), delta: delta.to_string() },
    );
}

pub fn emit_llm_done(app: &AppHandle, segment_id: &str, text: &str, question: &str) {
    let _ = app.emit(
        EVT_LLM_DONE,
        LlmDonePayload {
            segment_id: segment_id.to_string(),
            text: text.to_string(),
            question: question.to_string(),
        },
    );
}

pub fn emit_llm_error(app: &AppHandle, segment_id: &str, message: &str) {
    let _ = app.emit(
        EVT_LLM_ERROR,
        LlmErrorPayload { segment_id: segment_id.to_string(), message: message.to_string() },
    );
}

pub fn emit_audio_level(app: &AppHandle, level: f32) {
    let _ = app.emit(EVT_AUDIO_LEVEL, AudioLevelPayload { level });
}

/// Limpia la respuesta mostrada en el HUD (Alt+C).
pub fn emit_overlay_clear(app: &AppHandle) {
    let _ = app.emit(EVT_OVERLAY_CLEAR, ());
}
