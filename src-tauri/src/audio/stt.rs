//! Speech-to-Text local con `whisper-rs` (bindings de whisper.cpp).

use anyhow::{Context, Result};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

pub struct Transcription {
    pub text: String,
    pub language: String,
}

pub struct WhisperEngine {
    ctx: WhisperContext,
    path: String,
    language: String,
    threads: i32,
}

impl WhisperEngine {
    pub fn load(path: &str, language: &str, threads: i32) -> Result<Self> {
        let ctx = WhisperContext::new_with_params(path, WhisperContextParameters::default())
            .with_context(|| format!("cargando modelo Whisper desde '{path}'"))?;
        Ok(Self {
            ctx,
            path: path.to_string(),
            language: language.to_string(),
            threads: threads.max(1),
        })
    }

    pub fn needs_reload(&self, path: &str, language: &str, threads: i32) -> bool {
        self.path != path || self.language != language || self.threads != threads.max(1)
    }

    pub fn transcribe(&self, samples: &[f32]) -> Result<Transcription> {
        let mut state = self.ctx.create_state().context("creando estado de Whisper")?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_n_threads(self.threads);
        params.set_translate(false);
        params.set_no_context(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);

        let language = self.language.trim();
        if language.is_empty() || language.eq_ignore_ascii_case("auto") {
            // Detección automática de idioma: permite alternar ES/EN en la misma sesión.
            params.set_language(None);
        } else {
            params.set_language(Some(language));
        }

        state
            .full(params, samples)
            .context("ejecutando la transcripción con Whisper")?;

        let count = state.full_n_segments().context("contando segmentos")?;
        let mut text = String::new();
        for i in 0..count {
            let segment = state
                .full_get_segment_text(i)
                .with_context(|| format!("leyendo segmento {i}"))?;
            let segment = segment.trim();
            if segment.is_empty() {
                continue;
            }
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(segment);
        }

        Ok(Transcription { text: text.trim().to_string(), language: language.to_string() })
    }
}
