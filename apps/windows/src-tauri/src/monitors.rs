//! Real display enumeration.
//!
//! On Windows this uses `EnumDisplayMonitors`, so every physical monitor
//! appears as its own plate. Other platforms use the webview's monitor only to
//! keep the shell runnable during development on a Mac.

use tauri::AppHandle;

use crate::state::MonitorView;

#[cfg(not(target_os = "windows"))]
pub fn list(app: &AppHandle) -> Vec<MonitorView> {
    use tauri::Manager;

    let Some(window) = app.get_webview_window("main") else {
        return Vec::new();
    };
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    let Some(monitor) = monitor else {
        return Vec::new();
    };
    let size = monitor.size();
    let position = monitor.position();
    vec![MonitorView {
        id: "0".to_owned(),
        name: "This display".to_owned(),
        x: position.x,
        y: position.y,
        width: size.width.max(1),
        height: size.height.max(1),
        scale: (monitor.scale_factor() * 100.0).round() / 100.0,
        primary: true,
    }]
}

#[cfg(target_os = "windows")]
pub fn list(_app: &AppHandle) -> Vec<MonitorView> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CXSCREEN, SM_CYSCREEN,
    };

    // SAFETY: Windows calls this callback synchronously during
    // EnumDisplayMonitors. `data` carries the `Vec` pointer from that call and
    // stays alive until the enumeration returns.
    unsafe extern "system" fn callback(
        monitor: HMONITOR,
        _device: HDC,
        _clip: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        // SAFETY: LPARAM is the valid `*mut Vec<MonitorView>` passed below; the
        // callback runs only while that vector is alive on the caller stack.
        let output = unsafe { &mut *(data.0 as *mut Vec<MonitorView>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize =
            u32::try_from(std::mem::size_of::<MONITORINFOEXW>()).unwrap_or(u32::MAX);
        // SAFETY: `monitor` is supplied by the display enumeration, and `info`
        // is a writable local with cbSize set.
        let ok = unsafe { GetMonitorInfoW(monitor, &mut info.monitorInfo) };
        if !ok.as_bool() {
            return BOOL(1);
        }

        let mut dpi_x = 96_u32;
        let mut dpi_y = 96_u32;
        // SAFETY: `monitor` is a live HMONITOR from the callback; both output
        // pointers reference local u32 values.
        let dpi = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        let dpi = dpi.is_ok();
        let scale = if dpi && dpi_x > 0 {
            (f64::from(dpi_x) / 96.0 * 100.0).round() / 100.0
        } else {
            1.0
        };

        let device = String::from_utf16_lossy(
            &info.szDevice[..info
                .szDevice
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(info.szDevice.len())],
        );
        let number = device
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
            .parse::<u32>()
            .ok()
            .filter(|value| *value > 0)
            .unwrap_or_else(|| u32::try_from(output.len() + 1).unwrap_or(1));

        output.push(MonitorView {
            id: if device.is_empty() {
                format!("display-{number}")
            } else {
                device
            },
            name: format!("Display {number}"),
            x: info.monitorInfo.rcMonitor.left,
            y: info.monitorInfo.rcMonitor.top,
            width: u32::try_from(
                info.monitorInfo.rcMonitor.right - info.monitorInfo.rcMonitor.left,
            )
            .unwrap_or(1)
            .max(1),
            height: u32::try_from(
                info.monitorInfo.rcMonitor.bottom - info.monitorInfo.rcMonitor.top,
            )
            .unwrap_or(1)
            .max(1),
            scale,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
        BOOL(1)
    }

    let mut monitors: Vec<MonitorView> = Vec::new();
    // SAFETY: The callback receives a pointer to `monitors`, which lives for
    // the whole call. No clip rectangle or device context is required.
    let ok = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM(std::ptr::addr_of_mut!(monitors) as isize),
        )
    };
    if !ok.as_bool() || monitors.is_empty() {
        // SAFETY: GetSystemMetrics reads a fixed system metric and takes no
        // pointers.
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1);
        // SAFETY: GetSystemMetrics reads a fixed system metric and takes no
        // pointers.
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1);
        monitors.push(MonitorView {
            id: "primary".to_owned(),
            name: "Display 1".to_owned(),
            x: 0,
            y: 0,
            width: u32::try_from(width).unwrap_or(1),
            height: u32::try_from(height).unwrap_or(1),
            scale: 1.0,
            primary: true,
        });
    }
    monitors.sort_by_key(|monitor| (!monitor.primary, monitor.x, monitor.y));
    for (index, monitor) in monitors.iter_mut().enumerate() {
        monitor.id = index.to_string();
        monitor.name = if monitor.primary {
            "Primary Display".to_owned()
        } else {
            format!("Display {}", index + 1)
        };
    }
    monitors
}
