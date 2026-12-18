import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// @ts-expect-error process is provided by Node during the Vite build
const host = process.env.TAURI_DEV_HOST;

// https://vitejs.dev/config/
export default defineConfig(async () => ({
  plugins: [react()],

  // Tauri expects a fixed port and fails if it is not available.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      // Don't watch the Rust backend.
      ignored: ["**/src-tauri/**"],
    },
  },

  // Env variables starting with the prefix TAURI_ENV_* are exposed.
  envPrefix: ["VITE_", "TAURI_ENV_*"],

  build: {
    // Tauri uses Chromium on Windows and WebKit on macOS/Linux.
    target:
      // @ts-expect-error process is provided by Node during the Vite build
      process.env.TAURI_ENV_PLATFORM === "windows" ? "chrome105" : "safari13",
    // Don't minify for debug builds.
    // @ts-expect-error process is provided by Node during the Vite build
    minify: !process.env.TAURI_ENV_DEBUG ? "esbuild" : false,
    // Produce sourcemaps for debug builds.
    // @ts-expect-error process is provided by Node during the Vite build
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
}));
