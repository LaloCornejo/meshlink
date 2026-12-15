//! System tray presence and window show/hide helpers.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use crate::state::AppState;

#[derive(Clone, Debug)]
pub enum TrayEvent {
    OpenWindow,
    Quit,
}

#[cfg(not(windows))]
pub fn start_tray(_state: Arc<AppState>) -> Receiver<TrayEvent> {
    let (_tx, rx) = mpsc::channel();
    rx
}

#[cfg(not(windows))]
pub fn show_main_window() {}

#[cfg(not(windows))]
pub fn hide_main_window() {}

#[cfg(windows)]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use windows::Win32::Foundation::POINT;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, DispatchMessageW, EnumWindows,
        GetCursorPos, GetWindowTextW, GetWindowThreadProcessId, IMAGE_ICON, LR_LOADFROMFILE,
        LoadImageW, MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, PeekMessageW, PostQuitMessage,
        RegisterClassExW, SW_HIDE, SW_RESTORE, SW_SHOW, SetForegroundWindow, ShowWindowAsync,
        TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage,
        WINDOW_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL,
        WM_RBUTTONUP, WNDCLASSEXW,
    };
    use windows::core::{PCWSTR, w};

    use super::TrayEvent;
    use crate::engine;
    use crate::state;

    const TRAY_ID: u32 = 1;
    const CALLBACK_MESSAGE: u32 = WM_APP + 1;
    static SENDER: Mutex<Option<Sender<TrayEvent>>> = Mutex::new(None);
    static BACKEND: Mutex<Option<Arc<state::AppState>>> = Mutex::new(None);
    static MAIN_HWND: AtomicU32 = AtomicU32::new(0);

    fn wide(value: &str) -> Vec<u16> {
        OsStr::new(value)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn send(event: TrayEvent) {
        if let Ok(guard) = SENDER.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(event);
            }
        }
    }

    fn with_state<R>(default: R, f: impl FnOnce(&Arc<state::AppState>) -> R) -> R {
        if let Ok(guard) = BACKEND.lock() {
            if let Some(backend) = guard.as_ref() {
                return f(backend);
            }
        }
        default
    }

    fn menu_labels() -> (bool, bool, bool) {
        with_state((false, false, false), |backend| {
            let (target_running, edge_running) = engine::running(backend);
            let has_target = state::load_target().is_some();
            (target_running, edge_running, has_target)
        })
    }

    fn show_menu(hwnd: HWND) {
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        let (target_running, edge_running, has_target) = menu_labels();
        let open = wide("Open meshlink");
        let toggle_target = wide(if target_running {
            "Stop target"
        } else {
            "Start target"
        });
        let toggle_edge = wide(if edge_running {
            "Stop edge control"
        } else {
            "Start edge control"
        });
        let quit = wide("Quit");
        unsafe {
            let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(open.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, 2, PCWSTR(toggle_target.as_ptr()));
            let _ = AppendMenuW(
                menu,
                if has_target { MF_STRING } else { MF_STRING },
                3,
                PCWSTR(toggle_edge.as_ptr()),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, 4, PCWSTR(quit.as_ptr()));
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            let _ = SetForegroundWindow(hwnd);
            let result = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                point.x,
                point.y,
                Some(0),
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                Some(hwnd),
                WM_NULL,
                WPARAM(0),
                LPARAM(0),
            );
            match result.0 as u32 {
                1 => send(TrayEvent::OpenWindow),
                2 => {
                    with_state((), |backend| {
                        let (running, _) = engine::running(backend);
                        if running {
                            engine::stop_target(backend);
                        } else if let Err(error) = engine::start_target(backend) {
                            backend.log("app", &error);
                        }
                    });
                }
                3 => {
                    with_state((), |backend| {
                        let (_, running) = engine::running(backend);
                        if running {
                            engine::stop_edge(backend);
                        } else {
                            let side = state::load_layout().resolved_side;
                            let at_x = backend.last_edge_at_x.lock().ok().and_then(|value| *value);
                            if let Err(error) = engine::start_edge(backend, &side, at_x) {
                                backend.log("app", &error);
                            }
                        }
                    });
                }
                4 => send(TrayEvent::Quit),
                _ => {}
            }
        }
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            CALLBACK_MESSAGE => {
                let event = (lparam.0 & 0xFFFF) as u32;
                if event == WM_LBUTTONUP || event == WM_RBUTTONUP {
                    show_menu(hwnd);
                } else if event == WM_LBUTTONDBLCLK {
                    send(TrayEvent::OpenWindow);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = unsafe { ShowWindowAsync(hwnd, SW_HIDE) };
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe {
                windows::Win32::UI::WindowsAndMessaging::DefWindowProcW(
                    hwnd, message, wparam, lparam,
                )
            },
        }
    }

    fn icon_handle() -> windows::Win32::UI::WindowsAndMessaging::HICON {
        let Ok(dir) = state::ensure_data_dir() else {
            return windows::Win32::UI::WindowsAndMessaging::HICON::default();
        };
        let path = dir.join("tray-icon.ico");
        let _ = std::fs::write(&path, include_bytes!("../assets/icon.ico"));
        let wide_path = wide(&path.to_string_lossy());
        unsafe {
            match LoadImageW(
                None,
                PCWSTR(wide_path.as_ptr()),
                IMAGE_ICON,
                32,
                32,
                LR_LOADFROMFILE,
            ) {
                Ok(handle) => windows::Win32::UI::WindowsAndMessaging::HICON(handle.0),
                Err(_) => windows::Win32::UI::WindowsAndMessaging::HICON::default(),
            }
        }
    }

    fn update_tooltip(
        hwnd: HWND,
        added: &mut bool,
        icon: windows::Win32::UI::WindowsAndMessaging::HICON,
    ) {
        let (target_running, edge_running, _) = menu_labels();
        let tooltip = match (target_running, edge_running) {
            (true, true) => "meshlink · target and edge live",
            (true, false) => "meshlink · target live",
            (false, true) => "meshlink · edge live",
            (false, false) => "meshlink · target stopped",
        };
        let mut data = NOTIFYICONDATAW::default();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = TRAY_ID;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = CALLBACK_MESSAGE;
        data.hIcon = icon;
        let utf16 = wide(tooltip);
        for (index, unit) in utf16.into_iter().take(127).enumerate() {
            data.szTip[index] = unit;
        }
        unsafe {
            let _ = Shell_NotifyIconW(if *added { NIM_MODIFY } else { NIM_ADD }, &data);
            *added = true;
        }
    }

    pub fn start(state: Arc<state::AppState>, tx: Sender<TrayEvent>) {
        if let Ok(mut guard) = SENDER.lock() {
            *guard = Some(tx);
        }
        if let Ok(mut guard) = BACKEND.lock() {
            *guard = Some(state);
        }
        std::thread::spawn(move || unsafe {
            let class_name = w!("MeshlinkTrayWindow");
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassExW(&class);
            let hwnd = match CreateWindowExW(
                windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE(0),
                class_name,
                w!("meshlink tray"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(windows::Win32::UI::WindowsAndMessaging::HWND_MESSAGE),
                None,
                Some(hinstance.into()),
                None,
            ) {
                Ok(hwnd) => hwnd,
                Err(_) => return,
            };
            let icon = icon_handle();
            let mut added = false;
            update_tooltip(hwnd, &mut added, icon);
            let mut last_update = std::time::Instant::now();
            let mut message = MSG::default();
            loop {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                if last_update.elapsed() >= Duration::from_millis(800) {
                    last_update = std::time::Instant::now();
                    let (target_running, edge_running, _) = menu_labels();
                    let tooltip = match (target_running, edge_running) {
                        (true, true) => "meshlink · target and edge live",
                        (true, false) => "meshlink · target live",
                        (false, true) => "meshlink · edge live",
                        (false, false) => "meshlink · target stopped",
                    };
                    let mut data = NOTIFYICONDATAW::default();
                    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                    data.hWnd = hwnd;
                    data.uID = TRAY_ID;
                    data.uFlags = NIF_TIP;
                    for (index, unit) in wide(tooltip).into_iter().take(127).enumerate() {
                        data.szTip[index] = unit;
                    }
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }

    fn main_window() -> Option<HWND> {
        let pid = std::process::id();
        MAIN_HWND.store(0, Ordering::Relaxed);
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
            let pid = lparam.0 as u32;
            let mut owner = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut owner)) };
            if owner == pid {
                let mut title = [0u16; 256];
                let len = unsafe { GetWindowTextW(hwnd, &mut title) };
                if len > 0 {
                    let text = String::from_utf16_lossy(&title[..len as usize]);
                    if text.eq_ignore_ascii_case("meshlink") {
                        MAIN_HWND.store(hwnd.0 as u32, Ordering::Relaxed);
                        return windows::core::BOOL(0);
                    }
                }
            }
            windows::core::BOOL(1)
        }
        let _ = unsafe { EnumWindows(Some(callback), LPARAM(pid as isize)) };
        let raw = MAIN_HWND.load(Ordering::Relaxed);
        if raw == 0 {
            None
        } else {
            Some(HWND(raw as *mut core::ffi::c_void))
        }
    }

    pub fn show_main() {
        if let Some(hwnd) = main_window() {
            unsafe {
                let _ = ShowWindowAsync(hwnd, SW_SHOW);
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn hide_main() {
        if let Some(hwnd) = main_window() {
            unsafe {
                let _ = ShowWindowAsync(hwnd, SW_HIDE);
            }
        }
    }
}

#[cfg(windows)]
pub fn start_tray(state: Arc<AppState>) -> Receiver<TrayEvent> {
    let (tx, rx) = mpsc::channel();
    win::start(state, tx);
    rx
}

#[cfg(windows)]
pub fn show_main_window() {
    win::show_main();
}

#[cfg(windows)]
pub fn hide_main_window() {
    win::hide_main();
}
