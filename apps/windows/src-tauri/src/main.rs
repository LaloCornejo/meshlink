#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod engine;
mod monitors;
mod parse;
#[cfg(windows)]
mod startup;
#[cfg(not(windows))]
mod startup {
    pub fn enabled() -> bool {
        false
    }

    pub fn set_enabled(_enabled: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn refresh() {}

    pub fn apply_default(_app: &tauri::AppHandle) {}
}
mod state;
mod tray;

use std::sync::atomic::Ordering;
use std::time::Duration;

use tauri::{Manager, WindowEvent};

fn main() {
    let application = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .manage(state::AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::status,
            commands::start_target,
            commands::stop_target,
            commands::start_pairing,
            commands::pair_with_link,
            commands::confirm_pairing,
            commands::cancel_pairing,
            commands::start_edge,
            commands::stop_edge,
            commands::send_clipboard,
            commands::fetch_clipboard,
            commands::send_file,
            commands::start_screen,
            commands::stop_screen,
            commands::save_layout,
            commands::load_layout,
            commands::activity,
            commands::unpair,
            commands::open_data_dir,
            commands::set_launch_at_login,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            if let Err(error) = tray::setup(&handle) {
                app.state::<state::AppState>()
                    .log("app", &format!("tray: {error}"));
            }
            if !cfg!(debug_assertions) {
                startup::refresh();
            }
            startup::apply_default(&handle);
            let minimized = std::env::args().any(|arg| arg == "--minimized");
            if let Some(window) = app.get_webview_window("main") {
                if minimized {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.unminimize();
                }
            }
            engine::auto_start(&handle);

            let tick = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(2));
                engine::cleanup(&tick);
                tray::refresh(&tick);
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let state = app.state::<state::AppState>();
                if !state.quitting.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!());

    let application = match application {
        Ok(application) => application,
        Err(error) => {
            eprintln!("meshlink shell failed to start: {error}");
            std::process::exit(1);
        }
    };

    application.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            engine::shutdown(app);
        }
    });
}
