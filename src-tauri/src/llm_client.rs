//! Cliente LLM configurable y agnóstico, con streaming vía SSE.
//!
//! Soporta dos familias de API:
//!  - **OpenAI Chat Completions** (Groq, OpenRouter, Ollama/LM Studio y cualquier
//!    endpoint compatible con `POST {base}/chat/completions`).
//!  - **Google Gemini REST** (`POST {base}/v1beta/models/{model}:streamGenerateContent`).
//!
//! Cada delta de texto se emite al frontend con el evento `llm-chunk`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::sync::mpsc::UnboundedReceiver;

use crate::config::LlmConfig;
use crate::events::{self, PipelineState};
use crate::prompts::{build_messages, ChatMessage};
use crate::state::AppState;

pub struct LlmRequest {
    pub segment_id: String,
    pub question: String,
}

/* ------------------------------- Worker ---------------------------------- */

pub async fn run_worker(
    app: AppHandle,
    state: Arc<AppState>,
    mut rx: UnboundedReceiver<LlmRequest>,
) {
    while let Some(request) = rx.recv().await {
        events::emit_status(&app, PipelineState::Generating, None);

        let cancel = Arc::new(AtomicBool::new(false));
        *state.cancel.lock().expect("cancel mutex envenenado") = Some(cancel.clone());

        let result = stream_completion(&app, &state, &request, cancel.clone()).await;

        let cancelled = cancel.load(Ordering::SeqCst);
        match result {
            Ok(full_text) if !cancelled => {
                events::emit_llm_done(&app, &request.segment_id, &full_text, &request.question);
                state.push_history(crate::prompts::ChatTurn {
                    question: request.question.clone(),
                    answer: full_text,
                });
                events::emit_status(&app, PipelineState::Listening, None);
            }
            Ok(_) => {
                events::emit_status(&app, PipelineState::Listening, None);
            }
            Err(err) => {
                let message = format!("{err:#}");
                log::error!("LLM error: {message}");
                events::emit_llm_error(&app, &request.segment_id, &message);
                events::emit_status(&app, PipelineState::Error, Some(message));
            }
        }

        *state.cancel.lock().expect("cancel mutex envenenado") = None;
    }
}

/* ----------------------------- Streaming --------------------------------- */

async fn stream_completion(
    app: &AppHandle,
    state: &Arc<AppState>,
    request: &LlmRequest,
    cancel: Arc<AtomicBool>,
) -> Result<String> {
    let config = state.config_snapshot();
    let llm = config.llm.clone();
    validate_config(&llm)?;

    let history = state.history_snapshot();
    let messages = build_messages(&config.profile, &history, &request.question);

    let (url, body, provider) = build_request(&llm, &messages, true)?;
    log::info!("LLM -> {} ({})", url, llm.model);

    let client = http_client()?;
    let mut builder = client
        .post(&url)
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream");

    if provider == Provider::OpenAi && !llm.api_key.trim().is_empty() {
        builder = builder.header("Authorization", format!("Bearer {}", llm.api_key.trim()));
    }
    if llm.provider.eq_ignore_ascii_case("openrouter") {
        builder = builder
            .header("HTTP-Referer", "https://interview-assistant.local")
            .header("X-Title", "Interview Assistant");
    }

    let response = builder
        .json(&body)
        .send()
        .await
        .context("enviando solicitud al proveedor LLM")?;

    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        bail!("El proveedor respondió {status}: {}", truncate(&detail, 400));
    }

    let mut stream = response.bytes_stream();
    let mut buffer = String::new();
    let mut accumulated = String::new();

    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::SeqCst) {
            log::info!("Generación cancelada por el usuario");
            break;
        }
        let chunk = chunk.context("leyendo chunk del stream")?;
        buffer.push_str(&String::from_utf8_lossy(&chunk));

        while let Some(newline) = buffer.find('\n') {
            let line: String = buffer.drain(..=newline).collect();
            consume_sse_line(provider, &line, &mut accumulated, app, &request.segment_id)?;
        }
    }

    // El stream puede cerrarse sin un salto de línea final: procesa el resto
    // para no perder el último fragmento de la respuesta.
    if !buffer.trim().is_empty() {
        consume_sse_line(provider, &buffer, &mut accumulated, app, &request.segment_id)?;
    }

    Ok(accumulated.trim().to_string())
}

/// Procesa una línea SSE (`data: {...}`) acumulando y emitiendo el delta de texto.
fn consume_sse_line(
    provider: Provider,
    line: &str,
    accumulated: &mut String,
    app: &AppHandle,
    segment_id: &str,
) -> Result<()> {
    let line = line.trim();
    let Some(data) = line.strip_prefix("data:") else { return Ok(()) };
    let data = data.trim();
    if data.is_empty() || data == "[DONE]" {
        return Ok(());
    }
    if let Some(delta) = parse_delta(provider, data)? {
        accumulated.push_str(&delta);
        events::emit_llm_chunk(app, segment_id, &delta);
    }
    Ok(())
}

/* ------------------------------ Proveedores ------------------------------ */

#[derive(Clone, Copy, PartialEq, Eq)]
enum Provider {
    OpenAi,
    Gemini,
}

fn provider_of(llm: &LlmConfig) -> Provider {
    let is_gemini = llm.provider.eq_ignore_ascii_case("gemini")
        || llm.base_url.contains("generativelanguage.googleapis.com");
    if is_gemini {
        Provider::Gemini
    } else {
        Provider::OpenAi
    }
}

fn build_request(
    llm: &LlmConfig,
    messages: &[ChatMessage],
    stream: bool,
) -> Result<(String, Value, Provider)> {
    let base = llm.base_url.trim().trim_end_matches('/');
    let model = llm.model.trim();
    let provider = provider_of(llm);

    match provider {
        Provider::OpenAi => {
            let url = format!("{base}/chat/completions");
            let messages: Vec<Value> = messages
                .iter()
                .map(|m| json!({ "role": m.role, "content": m.content }))
                .collect();
            let body = json!({
                "model": model,
                "stream": stream,
                "temperature": 0.6,
                "max_tokens": 900,
                "messages": messages,
            });
            Ok((url, body, provider))
        }
        Provider::Gemini => {
            let key = llm.api_key.trim();
            // Solo el endpoint de streaming devuelve SSE (`data: {...}`); el de
            // prueba usa `generateContent`, que responde un objeto JSON plano.
            let url = if stream {
                format!("{base}/v1beta/models/{model}:streamGenerateContent?alt=sse&key={key}")
            } else {
                format!("{base}/v1beta/models/{model}:generateContent?key={key}")
            };
            let system = messages
                .iter()
                .find(|m| m.role == "system")
                .map(|m| m.content.clone())
                .unwrap_or_default();
            let contents: Vec<Value> = messages
                .iter()
                .filter(|m| m.role != "system")
                .map(|m| {
                    json!({
                        "role": if m.role == "assistant" { "model" } else { "user" },
                        "parts": [{ "text": m.content }],
                    })
                })
                .collect();
            let mut generation_config = json!({ "temperature": 0.6, "maxOutputTokens": 900 });
            // Gemini 2.5 Flash activa "thinking" por defecto y sus tokens de
            // razonamiento se descuentan de `maxOutputTokens`, truncando la
            // respuesta. En un asistente en vivo priorizamos latencia y una
            // respuesta completa, por lo que desactivamos el razonamiento.
            if model.contains("2.5-flash") {
                generation_config["thinkingConfig"] = json!({ "thinkingBudget": 0 });
            }
            let body = json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": contents,
                "generationConfig": generation_config,
            });
            Ok((url, body, provider))
        }
    }
}

fn parse_delta(provider: Provider, data: &str) -> Result<Option<String>> {
    let value: Value = match serde_json::from_str(data) {
        Ok(v) => v,
        // Algunos proveedores emiten líneas keep-alive o parciales: se ignoran.
        Err(_) => return Ok(None),
    };

    let text = match provider {
        Provider::OpenAi => value
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(Value::as_str)
            .map(str::to_string),
        Provider::Gemini => {
            let parts = value
                .get("candidates")
                .and_then(|c| c.get(0))
                .and_then(|c| c.get("content"))
                .and_then(|c| c.get("parts"))
                .and_then(Value::as_array);
            let mut text = String::new();
            if let Some(parts) = parts {
                for part in parts {
                    if let Some(chunk) = part.get("text").and_then(Value::as_str) {
                        text.push_str(chunk);
                    }
                }
            }
            (!text.is_empty()).then_some(text.as_str()).map(str::to_string)
        }
    };

    Ok(text.map(|t| t.to_string()))
}

fn validate_config(llm: &LlmConfig) -> Result<()> {
    if llm.base_url.trim().is_empty() {
        bail!("Falta la Base URL del proveedor LLM");
    }
    if llm.model.trim().is_empty() {
        bail!("Falta el modelo del proveedor LLM");
    }
    let local = llm.base_url.contains("localhost") || llm.base_url.contains("127.0.0.1");
    if llm.api_key.trim().is_empty() && !local && provider_of(llm) == Provider::Gemini {
        bail!("Falta la API Key de Google Gemini");
    }
    Ok(())
}

fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .build()
        .context("creando cliente HTTP")
}

/* --------------------------- Test de conexión ---------------------------- */

pub async fn test_connection(llm: &LlmConfig) -> Result<String> {
    validate_config(llm)?;
    let messages = vec![
        ChatMessage::system("Responde siempre en una sola línea."),
        ChatMessage::user("Responde únicamente con: OK"),
    ];
    let (url, mut body, provider) = build_request(llm, &messages, false)?;

    if provider == Provider::OpenAi {
        body["max_tokens"] = json!(16);
    } else if let Some(config) = body.get_mut("generationConfig") {
        config["maxOutputTokens"] = json!(16);
    }

    let client = http_client()?;
    let mut builder = client.post(&url).header("Content-Type", "application/json");
    if provider == Provider::OpenAi && !llm.api_key.trim().is_empty() {
        builder = builder.header("Authorization", format!("Bearer {}", llm.api_key.trim()));
    }

    let response = builder.json(&body).send().await.context("conectando con el proveedor")?;
    if !response.status().is_success() {
        let status = response.status();
        let detail = response.text().await.unwrap_or_default();
        bail!("{status}: {}", truncate(&detail, 400));
    }

    let value: Value = response.json().await.context("leyendo respuesta de prueba")?;
    let text = match provider {
        Provider::OpenAi => value
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(Value::as_str)
            .unwrap_or("(sin contenido)"),
        Provider::Gemini => value
            .get("candidates")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("content"))
            .and_then(|c| c.get("parts"))
            .and_then(|p| p.get(0))
            .and_then(|p| p.get("text"))
            .and_then(Value::as_str)
            .unwrap_or("(sin contenido)"),
    };

    Ok(format!("Conexión correcta · respuesta: {}", truncate(text, 80)))
}

fn truncate(value: &str, max: usize) -> String {
    let cleaned = value.trim();
    if cleaned.chars().count() <= max {
        cleaned.to_string()
    } else {
        let mut out: String = cleaned.chars().take(max).collect();
        out.push('…');
        out
    }
}
