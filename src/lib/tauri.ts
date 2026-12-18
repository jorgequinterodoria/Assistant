import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  EVENTS,
  type AppConfig,
  type AudioDevice,
  type AudioLevelPayload,
  type LlmChunkPayload,
  type LlmDonePayload,
  type LlmErrorPayload,
  type PipelineStatus,
  type TranscriptPayload,
} from "../types";

/* ------------------------------------------------------------------ */
/* Comandos expuestos por el backend Rust (#[tauri::command])          */
/* ------------------------------------------------------------------ */

export const api = {
  getConfig: () => invoke<AppConfig>("get_config"),
  saveConfig: (config: AppConfig) => invoke<void>("save_config", { config }),
  resetConfig: () => invoke<AppConfig>("reset_config"),

  listAudioDevices: () => invoke<AudioDevice[]>("list_audio_devices"),

  startSession: () => invoke<void>("start_session"),
  stopSession: () => invoke<void>("stop_session"),
  setPaused: (paused: boolean) => invoke<void>("set_paused", { paused }),

  /** Fuerza el envío del buffer actual a Whisper (Alt+Space). */
  flushTranscription: () => invoke<void>("flush_transcription"),
  /** Limpia la respuesta mostrada (Alt+C). */
  clearResponse: () => invoke<void>("clear_response"),
  /** Cancela la generación en curso. */
  cancelLlm: () => invoke<void>("cancel_llm"),

  /** Envía una pregunta manual escrita al LLM (útil para pruebas). */
  askLlm: (question: string) => invoke<void>("ask_llm", { question }),

  testLlmConnection: (config: AppConfig["llm"]) =>
    invoke<{ ok: boolean; message: string }>("test_llm_connection", { config }),

  getModelDir: () => invoke<string>("get_model_dir"),
  openModelDir: () => invoke<void>("open_model_dir"),
  setContentProtected: (enabled: boolean) =>
    invoke<void>("set_content_protected", { enabled }),
  setOverlayVisible: (visible: boolean) =>
    invoke<void>("set_overlay_visible", { visible }),
  toggleOverlay: () => invoke<void>("toggle_overlay"),
};

/* ------------------------------------------------------------------ */
/* Suscripción a eventos emitidos por el backend                       */
/* ------------------------------------------------------------------ */

export const on = {
  pipelineStatus: (cb: (p: PipelineStatus) => void): Promise<UnlistenFn> =>
    listen<PipelineStatus>(EVENTS.pipelineStatus, (e) => cb(e.payload)),
  transcriptReady: (cb: (p: TranscriptPayload) => void): Promise<UnlistenFn> =>
    listen<TranscriptPayload>(EVENTS.transcriptReady, (e) => cb(e.payload)),
  llmChunk: (cb: (p: LlmChunkPayload) => void): Promise<UnlistenFn> =>
    listen<LlmChunkPayload>(EVENTS.llmChunk, (e) => cb(e.payload)),
  llmDone: (cb: (p: LlmDonePayload) => void): Promise<UnlistenFn> =>
    listen<LlmDonePayload>(EVENTS.llmDone, (e) => cb(e.payload)),
  llmError: (cb: (p: LlmErrorPayload) => void): Promise<UnlistenFn> =>
    listen<LlmErrorPayload>(EVENTS.llmError, (e) => cb(e.payload)),
  audioLevel: (cb: (p: AudioLevelPayload) => void): Promise<UnlistenFn> =>
    listen<AudioLevelPayload>(EVENTS.audioLevel, (e) => cb(e.payload)),
  overlayClear: (cb: () => void): Promise<UnlistenFn> =>
    listen(EVENTS.overlayClear, () => cb()),
  configUpdated: (cb: (p: AppConfig) => void): Promise<UnlistenFn> =>
    listen<AppConfig>(EVENTS.configUpdated, (e) => cb(e.payload)),
};
