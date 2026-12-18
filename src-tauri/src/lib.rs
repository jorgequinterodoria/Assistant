//! Punto de entrada de la aplicación: registra plugins, atajos globales,
//! estado compartido y arranca el worker del LLM.

mod audio;
mod commands;
mod config;
mod events;
mod llm_client;
mod prompts;
mod state;

use std::sync::Arc;

use tauri::Manager;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::state::AppState;

pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_os::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    if shortcut == &Shortcut::new(Some(Modifiers::ALT), Code::KeyH) {
                        commands::action_toggle_overlay(app);
                    } else if shortcut == &Shortcut::new(Some(Modifiers::ALT), Code::Space) {
                        commands::action_flush(app);
                    } else if shortcut == &Shortcut::new(Some(Modifiers::ALT), Code::KeyC) {
                        commands::action_clear(app);
                    } else if shortcut == &Shortcut::new(Some(Modifiers::ALT), Code::KeyM) {
                        commands::action_toggle_paused(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();

            let app_config = config::load(&handle);
            let silero_model = config::model_dir(&handle)
                .ok()
                .map(|dir| dir.join("silero_vad.onnx"))
                .filter(|path| path.exists());

            let (llm_tx, llm_rx) = tokio::sync::mpsc::unbounded_channel();
            let state = Arc::new(AppState::new(app_config, llm_tx, silero_model));

            tauri::async_runtime::spawn(llm_client::run_worker(
                handle.clone(),
                state.clone(),
                llm_rx,
            ));

            app.manage(state);

            // El HUD debe ser invisible al compartir pantalla y permanecer encima.
            if let Some(overlay) = app.get_webview_window(commands::OVERLAY_LABEL) {
                let _ = overlay.set_content_protected(true);
                let _ = overlay.set_always_on_top(true);
            }

            register_shortcuts(&handle);

            log::info!("Interview Assistant iniciado");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_config,
            commands::save_config,
            commands::reset_config,
            commands::list_audio_devices,
            commands::start_session,
            commands::stop_session,
            commands::set_paused,
            commands::flush_transcription,
            commands::clear_response,
            commands::set_content_protected,
            commands::set_overlay_visible,
            commands::toggle_overlay,
            commands::cancel_llm,
            commands::ask_llm,
            commands::test_llm_connection,
            commands::get_model_dir,
            commands::open_model_dir,
        ])
        .run(tauri::generate_context!())
        .expect("error al ejecutar la aplicación Tauri");
}

fn register_shortcuts(app: &tauri::AppHandle) {
    let shortcuts = [
        Shortcut::new(Some(Modifiers::ALT), Code::KeyH),
        Shortcut::new(Some(Modifiers::ALT), Code::Space),
        Shortcut::new(Some(Modifiers::ALT), Code::KeyC),
        Shortcut::new(Some(Modifiers::ALT), Code::KeyM),
    ];

    let global_shortcut = app.global_shortcut();
    for shortcut in shortcuts {
        if let Err(err) = global_shortcut.register(shortcut) {
            log::warn!("No se pudo registrar el atajo {shortcut:?}: {err}");
        }
    }
}
