import { useEffect, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";

import { api, on } from "../lib/tauri";
import { withDefaults } from "../lib/store";
import { DEFAULT_CONFIG, type AppConfig } from "../types";

/**
 * Carga la configuración desde el backend y la mantiene sincronizada cuando
 * otra ventana (o un atajo) la modifica.
 */
export function useConfig() {
  const [config, setConfig] = useState<AppConfig | null>(null);

  useEffect(() => {
    let mounted = true;
    let unlisten: UnlistenFn | undefined;

    api
      .getConfig()
      .then((loaded) => {
        if (mounted) setConfig(withDefaults(loaded));
      })
      .catch(() => {
        if (mounted) setConfig(structuredClone(DEFAULT_CONFIG));
      });

    on
      .configUpdated((next) => {
        if (mounted) setConfig(withDefaults(next));
      })
      .then((fn) => {
        if (mounted) unlisten = fn;
        else fn();
      });

    return () => {
      mounted = false;
      unlisten?.();
    };
  }, []);

  return { config, setConfig };
}
