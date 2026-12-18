import { LazyStore } from "@tauri-apps/plugin-store";
import { DEFAULT_CONFIG, type AppConfig } from "../types";

/**
 * Store persistente en app_data_dir. La fuente de verdad de la configuración
 * vive en Rust; este store se usa como caché local del frontend para
 * preferencias de UI que no necesitan pasar por el backend.
 */
export const uiStore = new LazyStore("ui-preferences.json");

export async function loadUiPrefs(): Promise<{ lastView: "settings" | "overlay" }> {
  const lastView = await uiStore.get<"settings" | "overlay">("lastView");
  return { lastView: lastView ?? "settings" };
}

export async function saveLastView(view: "settings" | "overlay"): Promise<void> {
  await uiStore.set("lastView", view);
  await uiStore.save();
}

export function withDefaults(partial: Partial<AppConfig> | null): AppConfig {
  if (!partial) return structuredClone(DEFAULT_CONFIG);
  return {
    llm: { ...DEFAULT_CONFIG.llm, ...partial.llm },
    audio: { ...DEFAULT_CONFIG.audio, ...partial.audio },
    profile: { ...DEFAULT_CONFIG.profile, ...partial.profile },
    overlay: { ...DEFAULT_CONFIG.overlay, ...partial.overlay },
  };
}
