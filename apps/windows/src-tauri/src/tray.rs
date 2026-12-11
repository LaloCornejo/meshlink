//! System tray presence. Closing the window hides it; the tray owns Quit.

use std::sync::atomic::Ordering;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::engine;
use crate::state::{self, AppState};

pub fn setup(app: &AppHandle) -> Result<(), String> {
    let menu = build_menu(app)?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))
        .map_err(|error| error.to_string())?;

    TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("meshlink")
        .menu(&menu)
        .show_menu_on_left_click(cfg!(windows))
        .on_menu_event(|app, event| on_menu(app, &event.id.0))
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                if !cfg!(windows) {
                    show_main(tray.app_handle());
                }
            }
            TrayIconEvent::DoubleClick { .. } => show_main(tray.app_handle()),
            _ => {}
        })
        .build(app)
        .map_err(|error| error.to_string())?;
    refresh(app);
    Ok(())
}

fn build_menu(app: &AppHandle) -> Result<Menu<tauri::Wry>, String> {
    let state = app.state::<AppState>();
    let (target_running, edge_running) = engine::running(&state);
    let has_target = state::load_target().is_some();

    let open = MenuItem::with_id(app, "open", "Open meshlink", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    let first_separator = PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?;
    let target = MenuItem::with_id(
        app,
        "toggle-target",
        if target_running {
            "Stop target"
        } else {
            "Start target"
        },
        true,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let edge = MenuItem::with_id(
        app,
        "toggle-edge",
        if edge_running {
            "Stop edge control"
        } else {
            "Start edge control"
        },
        has_target,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let second_separator = PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)
        .map_err(|error| error.to_string())?;

    Menu::with_items(
        app,
        &[
            &open,
            &first_separator,
            &target,
            &edge,
            &second_separator,
            &quit,
        ],
    )
    .map_err(|error| error.to_string())
}

pub fn refresh(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (target_running, edge_running) = engine::running(&state);
    let has_target = state::load_target().is_some();
    let signature = format!("{target_running}:{edge_running}:{has_target}");
    {
        let Ok(mut current) = state.tray_signature.lock() else {
            return;
        };
        if *current == signature {
            return;
        }
        *current = signature;
    }

    let Some(tray) = app.tray_by_id("main") else {
        return;
    };
    if let Ok(menu) = build_menu(app) {
        let _ = tray.set_menu(Some(menu));
    }
    let tooltip = match (target_running, edge_running) {
        (true, true) => "meshlink · target and edge live",
        (true, false) => "meshlink · target live",
        (false, true) => "meshlink · edge live",
        (false, false) => "meshlink · target stopped",
    };
    let _ = tray.set_tooltip(Some(tooltip));
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        "open" => show_main(app),
        "toggle-target" => {
            let app = app.clone();
            std::thread::spawn(move || {
                let state = app.state::<AppState>();
                let (target_running, _) = engine::running(&state);
                let result = if target_running {
                    engine::stop_target(&app);
                    Ok(())
                } else {
                    engine::start_target(&app)
                };
                if let Err(error) = result {
                    state.log("app", &error);
                }
                refresh(&app);
                let _ = app.emit("state-changed", ());
            });
        }
        "toggle-edge" => {
            let app = app.clone();
            std::thread::spawn(move || {
                let state = app.state::<AppState>();
                let (_, edge_running) = engine::running(&state);
                if edge_running {
                    engine::stop_edge(&app);
                } else {
                    let side = state::load_layout().resolved_side;
                    let at_x = state.last_edge_at_x.lock().ok().and_then(|value| *value);
                    if let Err(error) = engine::start_edge(&app, &side, at_x) {
                        state.log("app", &error);
                    }
                }
                refresh(&app);
                let _ = app.emit("state-changed", ());
            });
        }
        "quit" => {
            let state = app.state::<AppState>();
            state.quitting.store(true, Ordering::SeqCst);
            engine::shutdown(app);
            app.exit(0);
        }
        _ => {}
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
