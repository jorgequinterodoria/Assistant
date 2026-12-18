import { useEffect, useState, type ReactNode } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2,
  Eye,
  EyeOff,
  FolderOpen,
  Loader2,
  PlugZap,
  RotateCcw,
  Save,
  Square,
  XCircle,
} from "lucide-react";

import { api, on } from "../lib/tauri";
import { useConfig } from "../hooks/useConfig";
import { STATUS_META, StatusDot } from "./StatusIndicator";
import {
  PROVIDER_PRESETS,
  type AudioConfig,
  type AudioDevice,
  type LlmConfig,
  type LlmProvider,
  type OverlayConfig,
  type PipelineState,
  type ProfileConfig,
} from "../types";

type ProviderKey = Exclude<LlmProvider, "custom">;

export function SettingsView() {
  const { config, setConfig } = useConfig();
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [modelDir, setModelDir] = useState("");
  const [status, setStatus] = useState<PipelineState>("idle");
  const [detail, setDetail] = useState<string | null>(null);
  const [dirty, setDirty] = useState(false);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{ ok: boolean; message: string } | null>(null);

  useEffect(() => {
    api.listAudioDevices().then(setDevices).catch(() => undefined);
    api.getModelDir().then(setModelDir).catch(() => undefined);

    const unlisteners: UnlistenFn[] = [];
    let mounted = true;
    const track = (p: Promise<UnlistenFn>) =>
      p.then((fn) => (mounted ? unlisteners.push(fn) : fn()));

    track(
      on.pipelineStatus((p) => {
        setStatus(p.state);
        setDetail(p.detail ?? null);
      })
    );
    track(on.llmError((p) => setDetail(p.message)));

    return () => {
      mounted = false;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  if (!config) {
    return (
      <div className="flex h-screen items-center justify-center text-sm text-zinc-400">
        <Loader2 className="mr-2 animate-spin" size={16} /> Cargando configuración…
      </div>
    );
  }

  const patchLlm = (value: Partial<LlmConfig>) => {
    setConfig((prev) => (prev ? { ...prev, llm: { ...prev.llm, ...value } } : prev));
    setDirty(true);
  };
  const patchAudio = (value: Partial<AudioConfig>) => {
    setConfig((prev) => (prev ? { ...prev, audio: { ...prev.audio, ...value } } : prev));
    setDirty(true);
  };
  const patchProfile = (value: Partial<ProfileConfig>) => {
    setConfig((prev) => (prev ? { ...prev, profile: { ...prev.profile, ...value } } : prev));
    setDirty(true);
  };
  const patchOverlay = (value: Partial<OverlayConfig>) => {
    setConfig((prev) => (prev ? { ...prev, overlay: { ...prev.overlay, ...value } } : prev));
    setDirty(true);
  };

  const applyPreset = (key: ProviderKey) => {
    const preset = PROVIDER_PRESETS[key];
    patchLlm({
      provider: key,
      base_url: preset.base_url,
      model: preset.models[0] ?? config.llm.model,
    });
    setTestResult(null);
  };

  const save = async () => {
    setSaving(true);
    try {
      await api.saveConfig(config);
      setDirty(false);
    } catch (error) {
      setDetail(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  };

  const start = async () => {
    try {
      if (dirty) {
        await api.saveConfig(config);
        setDirty(false);
      }
      setDetail(null);
      await api.startSession();
    } catch (error) {
      setDetail(error instanceof Error ? error.message : String(error));
    }
  };

  const resetAll = async () => {
    const next = await api.resetConfig();
    setConfig(next);
    setDirty(false);
    setTestResult(null);
  };

  const test = async () => {
    setTesting(true);
    setTestResult(null);
    try {
      setTestResult(await api.testLlmConnection(config.llm));
    } catch (error) {
      setTestResult({ ok: false, message: String(error) });
    } finally {
      setTesting(false);
    }
  };

  const running = status !== "idle" && status !== "error";
  const meta = STATUS_META[status];

  const pickWhisperModel = async () => {
    const selected = await openDialog({
      multiple: false,
      directory: false,
      filters: [{ name: "Whisper GGML", extensions: ["bin"] }],
    });
    if (typeof selected === "string") patchAudio({ whisper_model_path: selected });
  };

  return (
    <div className="mx-auto flex min-h-screen max-w-5xl flex-col gap-5 px-6 py-6">
      <header className="flex items-center justify-between">
        <div>
          <h1 className="text-xl font-semibold text-white">Interview Assistant</h1>
          <p className="text-xs text-zinc-400">
            Configura tu perfil, el proveedor LLM y el pipeline de audio local.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <span className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs">
            <StatusDot state={status} pulse={status === "listening" || status === "generating"} />
            <span className={meta.text}>{meta.label}</span>
          </span>
          {running ? (
            <button
              onClick={() => api.stopSession().catch(() => undefined)}
              className="flex items-center gap-2 rounded-lg bg-rose-500/20 px-3 py-1.5 text-xs font-medium text-rose-200 hover:bg-rose-500/30"
            >
              <Square size={14} /> Detener
            </button>
          ) : (
            <button
              onClick={start}
              className="flex items-center gap-2 rounded-lg bg-emerald-500/20 px-3 py-1.5 text-xs font-medium text-emerald-200 hover:bg-emerald-500/30"
            >
              ▶ Iniciar entrevista
            </button>
          )}
          <button
            onClick={() => api.toggleOverlay().catch(() => undefined)}
            className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs text-zinc-200 hover:bg-white/10"
          >
            <Eye size={14} /> HUD
          </button>
        </div>
      </header>

      {detail && (
        <div className="rounded-lg border border-amber-500/20 bg-amber-500/10 px-3 py-2 text-xs text-amber-200">
          {detail}
        </div>
      )}

      {/* ------------------------------ Perfil ------------------------------ */}
      <Section title="Perfil y vacante" hint="Se inyectan en el system prompt de cada respuesta.">
        <div className="grid gap-4 md:grid-cols-2">
          <TextArea
            label="Tu CV / perfil"
            value={config.profile.cv}
            onChange={(v) => patchProfile({ cv: v })}
            placeholder="Pega aquí tu CV en texto plano…"
          />
          <TextArea
            label="Descripción de la vacante"
            value={config.profile.job_description}
            onChange={(v) => patchProfile({ job_description: v })}
            placeholder="Pega aquí la Job Description…"
          />
        </div>
        <TextArea
          label="Instrucciones adicionales (opcional)"
          value={config.profile.extra_instructions}
          onChange={(v) => patchProfile({ extra_instructions: v })}
          placeholder="Ej: responde siempre en primera persona, evita tecnicismos…"
          rows={2}
        />
      </Section>

      {/* ------------------------------- LLM -------------------------------- */}
      <Section
        title="Proveedor LLM"
        hint="Puedes cambiar de modelo o API Key en segundos antes de entrar a la llamada."
      >
        <div className="flex flex-wrap gap-2">
          {(Object.keys(PROVIDER_PRESETS) as ProviderKey[]).map((key) => (
            <button
              key={key}
              onClick={() => applyPreset(key)}
              className={`rounded-lg border px-3 py-1.5 text-xs transition ${
                config.llm.provider === key
                  ? "border-sky-400/40 bg-sky-500/15 text-sky-200"
                  : "border-white/10 bg-white/5 text-zinc-300 hover:bg-white/10"
              }`}
            >
              {PROVIDER_PRESETS[key].label}
            </button>
          ))}
          <button
            onClick={() => patchLlm({ provider: "custom" })}
            className={`rounded-lg border px-3 py-1.5 text-xs transition ${
              config.llm.provider === "custom"
                ? "border-sky-400/40 bg-sky-500/15 text-sky-200"
                : "border-white/10 bg-white/5 text-zinc-300 hover:bg-white/10"
            }`}
          >
            Custom (OpenAI-compatible)
          </button>
        </div>

        <div className="grid gap-4 md:grid-cols-3">
          <Field label="Base URL">
            <input
              value={config.llm.base_url}
              onChange={(e) => patchLlm({ base_url: e.target.value })}
              className={inputClass}
              placeholder="https://api.groq.com/openai/v1"
            />
          </Field>
          <Field label="Model ID">
            <input
              value={config.llm.model}
              onChange={(e) => patchLlm({ model: e.target.value })}
              className={inputClass}
              placeholder="llama-3.3-70b-versatile"
              list="model-suggestions"
            />
            {config.llm.provider !== "custom" && (
              <datalist id="model-suggestions">
                {PROVIDER_PRESETS[config.llm.provider as ProviderKey]?.models.map((m) => (
                  <option key={m} value={m} />
                ))}
              </datalist>
            )}
          </Field>
          <Field label="API Key">
            <input
              type="password"
              value={config.llm.api_key}
              onChange={(e) => patchLlm({ api_key: e.target.value })}
              className={inputClass}
              placeholder="sk-…"
            />
          </Field>
        </div>

        <div className="flex items-center gap-3">
          <button
            onClick={test}
            disabled={testing}
            className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-xs text-zinc-200 hover:bg-white/10 disabled:opacity-50"
          >
            {testing ? <Loader2 size={14} className="animate-spin" /> : <PlugZap size={14} />}
            Probar conexión
          </button>
          {testResult && (
            <span
              className={`flex items-center gap-1.5 text-xs ${
                testResult.ok ? "text-emerald-300" : "text-rose-300"
              }`}
            >
              {testResult.ok ? <CheckCircle2 size={14} /> : <XCircle size={14} />}
              {testResult.message}
            </span>
          )}
        </div>
      </Section>

      {/* ------------------------------ Audio ------------------------------- */}
      <Section
        title="Audio y transcripción local"
        hint="Todo el procesamiento ocurre en tu equipo; no se envían datos de voz a ningún servicio."
      >
        <div className="grid gap-4 md:grid-cols-3">
          <Field label="Fuente de audio">
            <select
              value={config.audio.source}
              onChange={(e) => patchAudio({ source: e.target.value as AudioConfig["source"] })}
              className={inputClass}
            >
              <option value="system">Audio del sistema (loopback)</option>
              <option value="input">Dispositivo de entrada (mic / BlackHole)</option>
            </select>
          </Field>

          <Field label="Dispositivo de entrada">
            <select
              value={config.audio.input_device ?? ""}
              onChange={(e) => patchAudio({ input_device: e.target.value || null })}
              className={inputClass}
              disabled={config.audio.source !== "input"}
            >
              <option value="">Predeterminado del sistema</option>
              {devices.map((device) => (
                <option key={device.id} value={device.id}>
                  {device.name}
                  {device.is_default ? " (predeterminado)" : ""}
                </option>
              ))}
            </select>
            {config.audio.source === "system" ? (
              <span className="text-[11px] text-zinc-500">
                En modo «Sistema» se captura todo el audio de salida (reunión, navegador…),
                sin importar el dispositivo; no hace falta elegir ninguno.
              </span>
            ) : (
              <span className="text-[11px] text-zinc-500">
                Elige tu micrófono o diadema USB (o un dispositivo virtual como BlackHole).
              </span>
            )}
          </Field>

          <Field label="Modelo Whisper (.bin)">
            <div className="flex gap-2">
              <input
                value={config.audio.whisper_model_path}
                onChange={(e) => patchAudio({ whisper_model_path: e.target.value })}
                className={inputClass}
                placeholder="/ruta/a/ggml-base.bin"
              />
              <button
                onClick={pickWhisperModel}
                className="rounded-lg border border-white/10 bg-white/5 px-2 text-zinc-300 hover:bg-white/10"
                title="Seleccionar archivo"
              >
                <FolderOpen size={15} />
              </button>
            </div>
          </Field>

          <Field label="Idioma de Whisper">
            <select
              value={config.audio.whisper_language}
              onChange={(e) => patchAudio({ whisper_language: e.target.value })}
              className={inputClass}
            >
              <option value="auto">Detección automática (ES/EN)</option>
              <option value="es">Español</option>
              <option value="en">Inglés</option>
            </select>
          </Field>

          <Field label={`Silencio para cerrar turno: ${config.audio.vad_silence_ms} ms`}>
            <input
              type="range"
              min={800}
              max={1500}
              step={50}
              value={config.audio.vad_silence_ms}
              onChange={(e) => patchAudio({ vad_silence_ms: Number(e.target.value) })}
              className="w-full accent-sky-400"
            />
          </Field>

          <Field label={`Umbral VAD: ${config.audio.vad_threshold.toFixed(2)}`}>
            <input
              type="range"
              min={0.1}
              max={0.9}
              step={0.05}
              value={config.audio.vad_threshold}
              onChange={(e) => patchAudio({ vad_threshold: Number(e.target.value) })}
              className="w-full accent-sky-400"
            />
          </Field>
        </div>

        <div className="flex items-center gap-3 text-xs text-zinc-400">
          <span className="truncate">
            Carpeta de modelos: <span className="text-zinc-300">{modelDir || "—"}</span>
          </span>
          <button
            onClick={() => api.openModelDir().catch(() => undefined)}
            className="flex items-center gap-1.5 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1 text-zinc-200 hover:bg-white/10"
          >
            <FolderOpen size={13} /> Abrir carpeta
          </button>
          <span className="ml-auto">Hilos de Whisper:</span>
          <input
            type="number"
            min={1}
            max={16}
            value={config.audio.whisper_threads}
            onChange={(e) => patchAudio({ whisper_threads: Number(e.target.value) })}
            className="w-16 rounded border border-white/10 bg-white/5 px-2 py-1 text-zinc-100 outline-none"
          />
        </div>
      </Section>

      {/* ----------------------------- Overlay ------------------------------ */}
      <Section title="Apariencia del HUD" hint="El HUD es invisible para Zoom, Meet y Teams (content protection).">
        <div className="grid gap-4 md:grid-cols-3">
          <Field label={`Opacidad del fondo: ${Math.round(config.overlay.opacity * 100)}%`}>
            <input
              type="range"
              min={0.3}
              max={1}
              step={0.05}
              value={config.overlay.opacity}
              onChange={(e) => patchOverlay({ opacity: Number(e.target.value) })}
              className="w-full accent-sky-400"
            />
          </Field>
          <Field label={`Escala de texto: ${config.overlay.font_scale.toFixed(2)}x`}>
            <input
              type="range"
              min={0.8}
              max={1.6}
              step={0.05}
              value={config.overlay.font_scale}
              onChange={(e) => patchOverlay({ font_scale: Number(e.target.value) })}
              className="w-full accent-sky-400"
            />
          </Field>
          <Field label="Protección de captura">
            <div className="flex gap-2">
              <button
                onClick={() => api.setContentProtected(true).catch(() => undefined)}
                className="flex items-center gap-1.5 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1.5 text-xs text-zinc-200 hover:bg-white/10"
              >
                <EyeOff size={13} /> Activar
              </button>
              <button
                onClick={() => api.setContentProtected(false).catch(() => undefined)}
                className="flex items-center gap-1.5 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1.5 text-xs text-zinc-200 hover:bg-white/10"
              >
                <Eye size={13} /> Desactivar
              </button>
            </div>
          </Field>
        </div>
      </Section>

      {/* ---------------------------- Atajos -------------------------------- */}
      <Section title="Atajos globales" hint="Funcionan incluso con la ventana en segundo plano.">
        <ul className="grid gap-1.5 text-xs text-zinc-300 sm:grid-cols-2">
          <Shortcut keys="Alt + H" action="Mostrar / ocultar el HUD" />
          <Shortcut keys="Alt + Space" action="Forzar transcripción del buffer actual" />
          <Shortcut keys="Alt + C" action="Limpiar la respuesta en pantalla" />
          <Shortcut keys="Alt + M" action="Pausar / reanudar la escucha" />
        </ul>
      </Section>

      {/* ---------------------------- Guardar ------------------------------- */}
      <footer className="sticky bottom-0 flex items-center gap-3 border-t border-white/10 bg-[#0b0b10]/95 py-3">
        <button
          onClick={save}
          disabled={!dirty || saving}
          className="flex items-center gap-2 rounded-lg bg-sky-500 px-4 py-2 text-sm font-medium text-white hover:bg-sky-400 disabled:opacity-40"
        >
          {saving ? <Loader2 size={15} className="animate-spin" /> : <Save size={15} />}
          Guardar configuración
        </button>
        <button
          onClick={resetAll}
          className="flex items-center gap-2 rounded-lg border border-white/10 bg-white/5 px-4 py-2 text-sm text-zinc-300 hover:bg-white/10"
        >
          <RotateCcw size={15} /> Restablecer
        </button>
        {dirty && <span className="text-xs text-amber-300">Cambios sin guardar</span>}
      </footer>
    </div>
  );
}

const inputClass =
  "w-full rounded-lg border border-white/10 bg-white/5 px-3 py-2 text-sm text-zinc-100 outline-none placeholder:text-zinc-500 focus:border-sky-400/40 focus:bg-white/10";

function Section({
  title,
  hint,
  children,
}: {
  title: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <section className="rounded-2xl border border-white/10 bg-white/[0.03] p-5">
      <div className="mb-4">
        <h2 className="text-sm font-semibold text-white">{title}</h2>
        {hint && <p className="mt-0.5 text-xs text-zinc-400">{hint}</p>}
      </div>
      <div className="flex flex-col gap-4">{children}</div>
    </section>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex flex-col gap-1.5">
      <span className="text-xs font-medium text-zinc-400">{label}</span>
      {children}
    </label>
  );
}

function TextArea({
  label,
  value,
  onChange,
  placeholder,
  rows = 6,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  placeholder?: string;
  rows?: number;
}) {
  return (
    <Field label={label}>
      <textarea
        value={value}
        rows={rows}
        onChange={(e) => onChange(e.target.value)}
        placeholder={placeholder}
        className={`${inputClass} resize-y font-mono text-xs leading-relaxed`}
      />
    </Field>
  );
}

function Shortcut({ keys, action }: { keys: string; action: string }) {
  return (
    <li className="flex items-center gap-2">
      <kbd className="rounded border border-white/15 bg-white/10 px-1.5 py-0.5 font-mono text-[11px] text-zinc-100">
        {keys}
      </kbd>
      <span className="text-zinc-400">{action}</span>
    </li>
  );
}
