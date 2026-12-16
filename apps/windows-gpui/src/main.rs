#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod background;
mod engine;
mod input;
mod layout;
mod logging;
mod monitors;
mod parse;
mod qr;
mod startup;
mod state;
mod tray;

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, TaskExt, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

#[cfg(windows)]
fn application() -> gpui::Application {
    let platform: std::rc::Rc<dyn gpui::Platform> = std::rc::Rc::new(
        gpui_platform_windows::WindowsPlatform::new(false)
            .expect("failed to initialize Windows platform"),
    );
    gpui::Application::with_platform(platform)
}

#[cfg(target_os = "macos")]
fn application() -> gpui::Application {
    let platform: std::rc::Rc<dyn gpui::Platform> =
        std::rc::Rc::new(gpui_platform_macos::MacPlatform::new(false));
    gpui::Application::with_platform(platform)
}

use crate::app::AppView;
use crate::state::AppState;

fn main() {
    logging::init();
    let state = Arc::new(AppState::new());
    let run_state = state.clone();
    application().run(move |cx: &mut App| {
        input::bind_input_keys(cx);
        startup::start_watcher();
        startup::apply_default(&run_state);
        engine::auto_start(&run_state);

        let supervisor_state = run_state.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(2));
                engine::cleanup(&supervisor_state);
            }
        });

        let tray_rx = tray::start_tray(run_state.clone());
        let minimized = std::env::args().any(|arg| arg == "--minimized");
        let bounds = Bounds::centered(None, size(px(1200.), px(780.)), cx);
        let window_state = run_state.clone();
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("meshlink".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                show: !minimized,
                focus: !minimized,
                window_min_size: Some(size(px(920.), px(600.))),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let mut view = AppView::new(window_state, tray_rx, window, cx);
                    view.start_polling(cx);
                    view
                })
            },
        );
        opening.detach_and_log_err(cx);
        cx.activate(!minimized);
        cx.on_window_closed(|_cx, _window_id| {}).detach();
    });
    engine::shutdown(&state);
}
