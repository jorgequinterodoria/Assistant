  # Interview Assistant

Asistente de entrevistas en tiempo real (bilingüe **Español / Inglés**) construido con **Tauri v2** (Rust + React + TypeScript + Tailwind CSS).

Captura el audio del sistema (lo que dice el entrevistador) **sin unirse como bot a la llamada**, lo transcribe **100% en local** con VAD + Whisper y muestra sugerencias de respuesta en una ventana **overlay** que es **invisible al compartir pantalla** (Zoom, Google Meet, Teams).

---

## Características

- **Overlay protegido:** ventana sin bordes, transparente, siempre encima y con `set_content_protected(true)`, por lo que no aparece en capturas ni al compartir pantalla.
- **Pipeline de audio local:** captura del sistema (macOS) o de una fuente de entrada → resampleo a **16 kHz mono f32 PCM** → **VAD** (detección de voz) → **Whisper** (STT). Sin APIs externas para la voz.
- **Detección inteligente de fin de turno:** acumula el habla y dispara la transcripción tras un silencio sostenido configurable (**800–1500 ms**).
- **Detección automática de idioma:** Whisper alterna entre español e inglés dentro de la misma sesión.
- **Proveedor LLM agnóstico y en streaming:** compatible con la API *OpenAI Chat Completions* y *Google Gemini REST*. Presets para **Gemini, Groq, OpenRouter, Ollama/LM Studio** y **Custom OpenAI-compatible**.
- **Prompt dinámico:** inyecta tu CV + la oferta laboral, responde en el idioma de la última pregunta, usa viñetas en negrita, aplica metodología **STAR** y mantiene una ventana deslizante de las últimas interacciones.
- **Atajos globales y HUD** con indicador de estado discreto.

---

## Requisitos previos

| Herramienta | Versión mínima | Notas |
|---|---|---|
| Node.js | 18+ | Para el frontend Vite/React |
| Rust | 1.77+ | `rustup` |
| Tauri CLI | v2 | `cargo install tauri-cli --version "^2"` |
| Xcode CLT (macOS) | — | `xcode-select --install` |
| CMake (macOS) | — | Requerido por `whisper-rs` / `whisper.cpp` |

> La app usa `npm` en `tauri.conf.json` (`beforeDevCommand` / `beforeBuildCommand`). Si usas `pnpm`, ajusta esos comandos.

---

## Modelos requeridos (descarga manual)

La app **no** descarga modelos por sí sola. Debes colocarlos en el directorio de datos de la app.

### Whisper (STT) — formato GGML

1. Descarga un modelo desde el repositorio oficial de `whisper.cpp` en Hugging Face:
   - Repositorio: <https://huggingface.co/ggerganov/whisper.cpp/tree/main>
   - Ejemplos recomendados (bajo consumo de RAM, buena calidad):
     - `ggml-base-q5_1.bin` → <https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin>
     - `ggml-small-q5_1.bin` → <https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin>
     - `ggml-base.bin` (f16) → <https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin>
2. Colócalo donde quieras y **selecciónalo desde la UI** (sección *Audio y transcripción* → *Modelo Whisper*). El campo `whisper_model_path` guarda la ruta absoluta.

### Silero VAD (detección de voz) — formato ONNX

1. Descarga `silero_vad.onnx` (modelo v5) desde el repo oficial de Silero:
   - <https://github.com/snakers4/silero-vad/raw/master/src/silero_vad/data/silero_vad.onnx>
2. **Renómbralo a `silero_vad.onnx`** y colócalo dentro de la carpeta `models` del directorio de datos de la app (puedes abrirla desde la UI con el botón *Abrir carpeta de modelos*).

Rutas esperadas del directorio `models`:

- **macOS:** `~/Library/Application Support/com.jorgequintero.interviewassistant/models/`
- **Windows:** `%APPDATA%\com.jorgequintero.interviewassistant\models\`
- **Linux:** `~/.local/share/com.jorgequintero.interviewassistant/models/`

> Si **no** colocas `silero_vad.onnx`, la app usa un VAD por energía (menos preciso). Para compilar sin ONNX Runtime: `cargo build --no-default-features`.

---

## Instalación y ejecución

```bash
# 1. Dependencias del frontend
npm install

# 2. Modo desarrollo (compila Rust + Vite)
npm run tauri:dev

# 3. Build de producción (bundle .app/.exe/.deb)
npm run tauri:build
```

Verificaciones:

```bash
npm run typecheck     # TypeScript (tsc --noEmit)
cd src-tauri && cargo check   # Rust
```

---

## Permisos del sistema operativo

### macOS (primer arranque)

La app pedirá permisos; concédelos en **Ajustes del Sistema → Privacidad y seguridad**:

1. **Grabación de pantalla** — obligatorio para la captura de audio del sistema vía ScreenCaptureKit (no se graba video, solo se usa el *tap* de audio). Requiere **macOS 13+**.
2. **Micrófono** — solo si usas el modo *Entrada* / un dispositivo virtual (BlackHole) para pruebas.
3. **Accesibilidad / Monitorización de entrada** — necesarios para que funcionen los **atajos globales** (`Alt+H`, `Alt+Space`, etc.).

### Windows

1. **Configuración → Privacidad → Micrófono** — permite el acceso a aplicaciones de escritorio (modo *Entrada*).
2. En Windows, el modo **Entrada** usa el micrófono o una fuente virtual seleccionada.
   El loopback nativo del sistema todavía no está implementado.

---

## Captura de audio

- **macOS — Sistema:** usa `ScreenCaptureKit` (incluido, requiere **macOS 13+** y el permiso de *Grabación de pantalla*). Captura todo el audio de salida del sistema, **sin importar el dispositivo** (altavoces, diadema USB, etc.), así que oye la reunión aunque uses auriculares. No requiere drivers virtuales.
- **Windows — Sistema:** actualmente usa el modo de entrada, porque el loopback nativo WASAPI todavía no está implementado. Selecciona la fuente que debe alimentar la app (micrófono o audio virtual).
- **Entrada (cualquier SO):** selector de dispositivo; sirve para micrófono (incluida una **diadema USB**) o dispositivos virtuales como **BlackHole** en macOS.

Resampleo interno siempre a **16 kHz mono f32**.

---

## Atajos globales

| Atajo | Acción |
|---|---|
| `Alt + H` (⌥ + H) | Ocultar / mostrar el overlay |
| `Alt + Space` | Forzar el envío de la transcripción actual al LLM |
| `Alt + C` | Limpiar la pantalla / respuesta actual |
| `Alt + M` | Pausar / reanudar la escucha de audio |

---

## Proveedores LLM (presets)

| Proveedor | Base URL | Notas |
|---|---|---|
| Google Gemini | `https://generativelanguage.googleapis.com` | Free tier AI Studio. Ej: `gemini-2.5-flash` |
| Groq | `https://api.groq.com/openai/v1` | Free tier rápido. Ej: `llama-3.3-70b-versatile` |
| OpenRouter | `https://openrouter.ai/api/v1` | Modelos `:free`. Ej: `meta-llama/llama-3.3-70b-instruct:free` |
| Ollama / LM Studio | `http://localhost:11434/v1` | 100% local, sin API key |
| Custom | — | Cualquier endpoint compatible con OpenAI |

La configuración (CV, oferta laboral, API key, modelo, dispositivo de audio, etc.) se guarda en `config.json` dentro de `app_data_dir` y se puede editar en la vista **Configuración** antes de cada entrevista.

---

## Estructura del proyecto

```
src/                      # Frontend React + TS + Tailwind
  components/             # SettingsView (config) y OverlayHud (HUD)
  hooks/                  # useConfig
  lib/                    # tauri.ts (wrappers API/eventos), store.ts
  types.ts                # Contrato de configuración y eventos

src-tauri/                # Backend Rust
  src/
    audio/                # capture, resampler, vad, stt, pipeline
    llm_client.rs         # Cliente streaming OpenAI/Gemini
    prompts.rs            # System prompt dinámico + historial
    commands.rs           # Comandos #[tauri::command]
    state.rs, config.rs   # Estado compartido y persistencia
    events.rs             # Nombres de eventos Tauri
  capabilities/           # Permisos ACL (default.json)
  tauri.conf.json         # Ventanas `settings` y `overlay`
```

### Eventos backend → frontend

`pipeline-status`, `transcript-ready`, `llm-chunk`, `llm-done`, `llm-error`, `audio-level`, `overlay-clear`, `config-updated`.

---

## Flujo de uso

1. Abre la vista **Configuración** y completa: CV, oferta laboral, proveedor LLM + API key + modelo.
2. Selecciona el modelo Whisper (`.bin`) y el dispositivo de audio.
3. Ajusta el silencio de fin de turno (800–1500 ms) y la opacidad del HUD.
4. Pulsa **Start** para iniciar la sesión; el overlay aparecerá siempre encima e invisible al compartir pantalla.
5. Usa los atajos globales para controlar la captura durante la entrevista.
