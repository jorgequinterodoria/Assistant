import { useEffect, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { EyeOff, Pause, Play, Send, Trash2 } from "lucide-react";

import { api, on } from "../lib/tauri";
import { useConfig } from "../hooks/useConfig";
import { STATUS_META, StatusDot } from "./StatusIndicator";
import type { PipelineState } from "../types";

export function OverlayHud() {
  const { config } = useConfig();
  const [state, setState] = useState<PipelineState>("idle");
  const [detail, setDetail] = useState<string | null>(null);
  const [transcript, setTranscript] = useState("");
  const [answer, setAnswer] = useState("");
  const [level, setLevel] = useState(0);
  const [manual, setManual] = useState("");
  const activeSegment = useRef<string | null>(null);

  useEffect(() => {
    const unlisteners: UnlistenFn[] = [];
    let mounted = true;
    const track = (p: Promise<UnlistenFn>) =>
      p.then((fn) => {
        if (mounted) unlisteners.push(fn);
        else fn();
      });

    track(
      on.pipelineStatus((p) => {
        setState(p.state);
        setDetail(p.detail ?? null);
      })
    );
    track(
      on.transcriptReady((p) => {
        setTranscript(p.text);
        setAnswer("");
        activeSegment.current = p.segment_id;
      })
    );
    track(
      on.llmChunk((p) => {
        if (activeSegment.current !== p.segment_id) return;
        setAnswer((prev) => prev + p.delta);
      })
    );
    track(
      on.llmDone((p) => {
        if (activeSegment.current === p.segment_id) setAnswer(p.text);
      })
    );
    track(
      on.llmError((p) => {
        if (activeSegment.current === p.segment_id) {
          setState("error");
          setDetail(p.message);
        }
      })
    );
    track(on.audioLevel((p) => setLevel(p.level)));
    track(
      on.overlayClear(() => {
        setTranscript("");
        setAnswer("");
        setDetail(null);
        activeSegment.current = null;
      })
    );

    return () => {
      mounted = false;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  const paused = state === "paused";
  const meta = STATUS_META[state];
  const opacity = config?.overlay.opacity ?? 0.85;
  const scale = config?.overlay.font_scale ?? 1;

  const submitManual = () => {
    const value = manual.trim();
    if (!value) return;
    api.askLlm(value).catch(() => undefined);
    setManual("");
  };

  return (
    <div className="flex h-screen w-screen items-stretch p-2">
      <div
        className="flex w-full flex-col overflow-hidden rounded-xl border border-hud-border shadow-2xl backdrop-blur-md"
        style={{ backgroundColor: `rgba(15, 15, 20, ${opacity})` }}
      >
        {/* Barra superior arrastrable */}
        <header
          data-tauri-drag-region
          className="flex items-center gap-2 border-b border-hud-border px-3 py-1.5 text-[11px] text-hud-muted"
        >
          <StatusDot state={state} pulse={state === "listening" || state === "generating"} />
          <span className={`font-medium ${meta.text}`}>{meta.label}</span>

          {/* Medidor de nivel discreto */}
          <span className="ml-1 h-1 w-16 overflow-hidden rounded-full bg-white/10">
            <span
              className="block h-full rounded-full bg-emerald-400/70 transition-[width] duration-100"
              style={{ width: `${Math.round(level * 100)}%` }}
            />
          </span>

          <span className="ml-auto flex items-center gap-1">
            <button
              title={paused ? "Reanudar escucha (Alt+M)" : "Pausar escucha (Alt+M)"}
              onClick={() => api.setPaused(!paused).catch(() => undefined)}
              className="rounded p-1 hover:bg-white/10"
            >
              {paused ? <Play size={13} /> : <Pause size={13} />}
            </button>
            <button
              title="Limpiar (Alt+C)"
              onClick={() => api.clearResponse().catch(() => undefined)}
              className="rounded p-1 hover:bg-white/10"
            >
              <Trash2 size={13} />
            </button>
            <button
              title="Ocultar HUD (Alt+H)"
              onClick={() => api.setOverlayVisible(false).catch(() => undefined)}
              className="rounded p-1 hover:bg-white/10"
            >
              <EyeOff size={13} />
            </button>
          </span>
        </header>

        {/* Transcripción en vivo */}
        <div className="border-b border-hud-border px-3 py-1.5">
          <p className="line-clamp-2 text-[11px] leading-snug text-hud-muted">
            {transcript || "— esperando al entrevistador —"}
          </p>
        </div>

        {/* Respuesta en streaming */}
        <div className="hud-scroll flex-1 overflow-y-auto px-3 py-2">
          {detail && (
            <p className="mb-2 rounded bg-rose-500/10 px-2 py-1 text-[11px] text-rose-300">
              {detail}
            </p>
          )}
          {answer ? (
            <AnswerBody text={answer} scale={scale} />
          ) : (
            <p className="text-[12px] italic text-white/30">
              La sugerencia de respuesta aparecerá aquí…
            </p>
          )}
        </div>

        {/* Entrada manual para pruebas */}
        <div className="flex items-center gap-1.5 border-t border-hud-border px-2 py-1.5">
          <input
            value={manual}
            onChange={(e) => setManual(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submitManual();
            }}
            placeholder="Escribe una pregunta (pruebas)…"
            className="min-w-0 flex-1 rounded bg-white/5 px-2 py-1 text-[12px] text-white/90 outline-none placeholder:text-white/25 focus:bg-white/10"
          />
          <button
            onClick={submitManual}
            className="rounded bg-sky-500/20 p-1.5 text-sky-300 hover:bg-sky-500/30"
            title="Enviar (Enter)"
          >
            <Send size={13} />
          </button>
        </div>
      </div>
    </div>
  );
}

/** Render minimalista de viñetas + **negritas** sin dependencias. */
function AnswerBody({ text, scale }: { text: string; scale: number }) {
  const lines = text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);

  return (
    <div className="space-y-1.5" style={{ fontSize: `${13 * scale}px` }}>
      {lines.map((line, index) => {
        const isBullet = /^[-*•]\s+/.test(line);
        const content = isBullet ? line.replace(/^[-*•]\s+/, "") : line;
        if (isBullet) {
          return (
            <div key={index} className="flex gap-2">
              <span className="mt-[7px] h-1.5 w-1.5 shrink-0 rounded-full bg-sky-400" />
              <p className="leading-snug text-white/95">{renderBold(content)}</p>
            </div>
          );
        }
        return (
          <p key={index} className="font-semibold leading-snug text-white">
            {renderBold(content)}
          </p>
        );
      })}
    </div>
  );
}

function renderBold(text: string) {
  return text.split(/(\*\*[^*]+\*\*)/g).map((part, index) => {
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return (
        <strong key={index} className="font-semibold text-sky-300">
          {part.slice(2, -2)}
        </strong>
      );
    }
    return <span key={index}>{part}</span>;
  });
}
