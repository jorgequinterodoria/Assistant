import type { PipelineState } from "../types";

export const STATUS_META: Record<
  PipelineState,
  { label: string; dot: string; text: string }
> = {
  idle: { label: "Inactivo", dot: "bg-zinc-500", text: "text-zinc-400" },
  listening: { label: "Escuchando...", dot: "bg-emerald-400", text: "text-emerald-300" },
  transcribing: { label: "Procesando voz...", dot: "bg-amber-400", text: "text-amber-300" },
  generating: { label: "Generando...", dot: "bg-sky-400", text: "text-sky-300" },
  paused: { label: "Pausado", dot: "bg-zinc-500", text: "text-zinc-400" },
  error: { label: "Error", dot: "bg-rose-500", text: "text-rose-300" },
};

export function StatusDot({ state, pulse }: { state: PipelineState; pulse?: boolean }) {
  const meta = STATUS_META[state];
  return (
    <span
      className={`inline-block h-2 w-2 rounded-full ${meta.dot} ${
        pulse ? "animate-pulse-soft" : ""
      }`}
    />
  );
}
