//! Construcción del system prompt dinámico y del historial de conversación.
//!
//! Reglas de formato exigidas al LLM:
//!  - Responder en el MISMO idioma de la última pregunta (ES/EN).
//!  - Viñetas cortas en negrita para lectura rápida.
//!  - Metodología STAR en preguntas conductuales.
//!  - Respuestas directas y al grano en preguntas técnicas.

use serde::{Deserialize, Serialize};

use crate::config::ProfileConfig;

pub const MAX_HISTORY_TURNS: usize = 6;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatTurn {
    pub question: String,
    pub answer: String,
}

/// Mensaje neutro reutilizable por los distintos clientes LLM.
#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn system(content: impl Into<String>) -> Self {
        Self { role: "system".into(), content: content.into() }
    }
    pub fn user(content: impl Into<String>) -> Self {
        Self { role: "user".into(), content: content.into() }
    }
    pub fn assistant(content: impl Into<String>) -> Self {
        Self { role: "assistant".into(), content: content.into() }
    }
}

pub fn build_system_prompt(profile: &ProfileConfig) -> String {
    let cv = non_empty(&profile.cv, "(no se proporcionó perfil/CV)");
    let jd = non_empty(&profile.job_description, "(no se proporcionó descripción de la vacante)");
    let extra = profile.extra_instructions.trim();

    let mut prompt = format!(
        r#"Estás asistiendo a un candidato DURANTE una entrevista de trabajo en vivo.
Recibes la transcripción de lo que dice el entrevistador y debes generar, en segundos,
la mejor respuesta posible para que el candidato la lea en voz alta.

# PERFIL DEL CANDIDATO (CV)
{cv}

# DESCRIPCIÓN DE LA VACANTE (JOB DESCRIPTION)
{jd}

# REGLAS DE FORMATO (OBLIGATORIAS)
1. IDIOMA: responde SIEMPRE en el mismo idioma de la última pregunta (español o inglés). No mezcles idiomas.
2. LONGITUD: máximo 8 viñetas. Cada viñeta de 1-2 líneas.
3. ESTILO: usa **negritas** para las palabras clave al inicio de cada viñeta. Sin párrafos largos, sin introducciones ni cierres.
4. PREGUNTAS CONDUCTUALES (situaciones, conflictos, liderazgo): estructura la respuesta con la metodología STAR (Situación, Tarea, Acción, Resultado), etiquetando cada parte.
5. PREGUNTAS TÉCNICAS: ve directo al grano, primero la definición/solución y luego 2-3 puntos de detalle o ejemplo.
6. Si la transcripción parece incompleta o ambigua, interpreta la intención más probable y responde a esa pregunta; no pidas aclaraciones.
7. Basa las respuestas en el perfil del candidato. No inventes empresas, títulos ni tecnologías que no aparezcan en el CV.
"#
    );

    if !extra.is_empty() {
        prompt.push_str("\n# INSTRUCCIONES ADICIONALES DEL CANDIDATO\n");
        prompt.push_str(extra);
        prompt.push('\n');
    }
    prompt
}

/// Construye la secuencia de mensajes: system + historial reciente + pregunta actual.
pub fn build_messages(
    profile: &ProfileConfig,
    history: &[ChatTurn],
    question: &str,
) -> Vec<ChatMessage> {
    let mut messages = Vec::with_capacity(history.len() * 2 + 2);
    messages.push(ChatMessage::system(build_system_prompt(profile)));

    for turn in history {
        messages.push(ChatMessage::user(format!("Entrevistador: {}", turn.question)));
        messages.push(ChatMessage::assistant(turn.answer.clone()));
    }

    messages.push(ChatMessage::user(format!(
        "Entrevistador (nueva pregunta): {question}"
    )));
    messages
}

fn non_empty<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    }
}
