/**
 * Contrato compartido entre el frontend (React) y el backend (Rust/Tauri).
 * Los nombres de campos usan snake_case porque Rust los serializa tal cual
 * (`#[serde(rename_all = "snake_case")]` en todas las estructuras).
 */

export type LlmProvider =
  | "gemini"
  | "groq"
  | "openrouter"
  | "ollama"
  | "custom";

export interface LlmConfig {
  provider: LlmProvider;
  /** Base URL del endpoint compatible. Ej: https://api.groq.com/openai/v1 */
  base_url: string;
  api_key: string;
  model: string;
}

export type AudioSourceKind = "system" | "input";

export interface AudioConfig {
  /** "system" = loopback del sistema; "input" = dispositivo de entrada (mic o BlackHole). */
  source: AudioSourceKind;
  /** Nombre exacto del dispositivo de entrada cuando source === "input". */
  input_device: string | null;
  /** Silencio sostenido (ms) para cerrar el turno. Rango 800-1500. */
  vad_silence_ms: number;
  /** Umbral de probabilidad de voz 0..1 para Silero VAD. */
  vad_threshold: number;
  /** Ruta absoluta al modelo GGML de Whisper. */
  whisper_model_path: string;
  /** "auto" => detección automática de idioma. */
  whisper_language: string;
  /** Número de hilos de cómputo para Whisper. */
  whisper_threads: number;
}

export interface ProfileConfig {
  /** CV / perfil en texto plano. */
  cv: string;
  /** Descripción de la vacante. */
  job_description: string;
  /** Instrucciones extra opcionales para el system prompt. */
  extra_instructions: string;
}

export interface OverlayConfig {
  /** Opacidad del fondo del HUD 0.3 - 1.0 */
  opacity: number;
  /** Escala tipográfica 0.8 - 1.6 */
  font_scale: number;
}

export interface AppConfig {
  llm: LlmConfig;
  audio: AudioConfig;
  profile: ProfileConfig;
  overlay: OverlayConfig;
}

export interface AudioDevice {
  /** Identificador estable usado en la config. */
  id: string;
  /** Nombre legible para la UI. */
  name: string;
  is_default: boolean;
}

export type PipelineState =
  | "idle"
  | "listening"
  | "transcribing"
  | "generating"
  | "paused"
  | "error";

export interface PipelineStatus {
  state: PipelineState;
  detail?: string;
}

export interface TranscriptPayload {
  segment_id: string;
  text: string;
  language: string;
  final: boolean;
}

export interface LlmChunkPayload {
  segment_id: string;
  delta: string;
}

export interface LlmDonePayload {
  segment_id: string;
  text: string;
  question: string;
}

export interface LlmErrorPayload {
  segment_id: string;
  message: string;
}

export interface AudioLevelPayload {
  /** RMS normalizado 0..1 */
  level: number;
}

export interface ChatTurn {
  question: string;
  answer: string;
}

/** Nombres canónicos de eventos emitidos por el backend. */
export const EVENTS = {
  pipelineStatus: "pipeline-status",
  transcriptReady: "transcript-ready",
  llmChunk: "llm-chunk",
  llmDone: "llm-done",
  llmError: "llm-error",
  audioLevel: "audio-level",
  overlayClear: "overlay-clear",
  configUpdated: "config-updated",
} as const;

export const DEFAULT_CONFIG: AppConfig = {
  llm: {
    provider: "gemini",
    base_url: "https://generativelanguage.googleapis.com",
    api_key: "",
    model: "gemini-2.5-flash",
  },
  audio: {
    source: "system",
    input_device: null,
    vad_silence_ms: 1000,
    vad_threshold: 0.5,
    whisper_model_path: "",
    whisper_language: "auto",
    whisper_threads: 4,
  },
  profile: {
    cv: "",
    job_description: "",
    extra_instructions: "",
  },
  overlay: {
    opacity: 0.85,
    font_scale: 1,
  },
};

/** Presets de proveedores mostrados como botones rápidos en la UI. */
export const PROVIDER_PRESETS: Record<
  Exclude<LlmProvider, "custom">,
  { label: string; base_url: string; models: string[]; needs_key: boolean }
> = {
  gemini: {
    label: "Google Gemini (AI Studio)",
    base_url: "https://generativelanguage.googleapis.com",
    models: ["gemini-2.5-flash", "gemini-2.5-flash-lite", "gemini-2.0-flash"],
    needs_key: true,
  },
  groq: {
    label: "Groq (ultra rápido)",
    base_url: "https://api.groq.com/openai/v1",
    models: ["llama-3.3-70b-versatile", "openai/gpt-oss-120b", "llama-3.1-8b-instant"],
    needs_key: true,
  },
  openrouter: {
    label: "OpenRouter (:free)",
    base_url: "https://openrouter.ai/api/v1",
    models: [
      "meta-llama/llama-3.3-70b-instruct:free",
      "google/gemma-2-9b-it:free",
      "qwen/qwen-2.5-72b-instruct:free",
    ],
    needs_key: true,
  },
  ollama: {
    label: "Ollama / LM Studio (local)",
    base_url: "http://localhost:11434/v1",
    models: ["llama3.1", "qwen2.5", "mistral"],
    needs_key: false,
  },
};
