//! Tauri shell. The real target logic lands in M2 and lives in `meshlink-net`
//! and `meshlink-input`, never in the webview.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tauri::command]
fn version() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![version])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
