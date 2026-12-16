//! GPUI application view for the Windows meshlink client.

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, BoxShadow, Context, Entity, Image, ImageFormat, MouseButton, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, Render, Stateful, Window, WindowControlArea, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, rgb, rgba, size,
};
use serde::{Deserialize, Serialize};

use crate::engine;
use crate::input::TextInput;
use crate::layout::{
    self, Bridge, Plate, build_plates, compute_bridges, compute_edge, reconcile_layout, snap_plate,
    world_box,
};
use crate::state::{AppState, LayoutSettings, LogLine, Point as DataPoint, Status};
use crate::tray::{TrayEvent, hide_main_window, show_main_window};

const BG: u32 = 0x06080C;
const PLATE_TOP: u32 = 0x0E141C;
const PLATE_BOTTOM: u32 = 0x090D12;
const PANEL_RAISED: u32 = 0x0D121A;
const PANEL_SOFT: u32 = 0x080C12;
const HAIRLINE: u32 = 0x1B1F26;
const TEXT: u32 = 0xE9EEF1;
const MUTED: u32 = 0x8B99A4;
const FAINT: u32 = 0x55626C;
const ION: u32 = 0x5FE3CE;
const AMBER: u32 = 0xE8B25C;
const CORAL: u32 = 0xF0716B;

const SIDEBAR_WIDTH: f32 = 238.0;
const INSPECTOR_WIDTH: f32 = 264.0;
const TITLEBAR_HEIGHT: f32 = 52.0;
const STATUSBAR_HEIGHT: f32 = 30.0;
const CANVAS_HEADER_HEIGHT: f32 = 86.0;
const OUTER_MARGIN: f32 = 12.0;
const CARD_GAP: f32 = 10.0;
const CARD_RADIUS: f32 = 20.0;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
struct UiPrefs {
    #[serde(default)]
    left_collapsed: bool,
    #[serde(default)]
    right_collapsed: bool,
}

fn load_prefs() -> UiPrefs {
    std::fs::read(crate::state::data_dir().join("ui-prefs.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn save_prefs(prefs: &UiPrefs) {
    let _ = crate::state::ensure_data_dir();
    if let Ok(bytes) = serde_json::to_vec_pretty(prefs) {
        let _ = std::fs::write(crate::state::data_dir().join("ui-prefs.json"), bytes);
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

fn short_id(value: &str) -> String {
    if value.is_empty() {
        "identity pending".to_owned()
    } else if value.len() <= 8 {
        value.to_owned()
    } else {
        value[..8].to_owned()
    }
}

fn group_id(value: &str) -> String {
    value
        .as_bytes()
        .chunks(4)
        .map(|chunk| String::from_utf8_lossy(chunk).to_uppercase())
        .collect::<Vec<_>>()
        .join("-")
}

fn format_sas(sas: &str) -> String {
    if sas.len() == 6 {
        format!("{} {}", &sas[..3], &sas[3..])
    } else {
        sas.to_owned()
    }
}

fn platform_label(platform: &str) -> &'static str {
    match platform {
        "mac" => "macOS",
        "windows" => "Windows",
        "iphone" => "iPhone",
        "ipad" => "iPad",
        _ => "Device",
    }
}

fn image_asset(bytes: &[u8], id: u64) -> Arc<Image> {
    Arc::new(Image {
        format: ImageFormat::Png,
        bytes: bytes.to_vec(),
        id,
    })
}

fn qr_asset(link: &str) -> Option<Arc<Image>> {
    let bytes = crate::qr::styled_qr_png(link)?;
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in link.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    Some(Arc::new(Image {
        format: ImageFormat::Png,
        bytes,
        id: hash | 0x5152_0000_0000_0000,
    }))
}

fn dot(color: u32) -> impl IntoElement {
    div().size(px(5.)).rounded(px(3.)).bg(rgb(color)).flex_none()
}

fn status_dot(engine_present: bool, live: bool) -> impl IntoElement {
    dot(if !engine_present {
        CORAL
    } else if live {
        ION
    } else {
        FAINT
    })
}

/// Uppercase micro label, matching Swift `MicroLabel` (9pt semibold, faint).
fn micro_label(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(9.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(FAINT))
        .child(text)
}

fn base_button(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(12.))
        .rounded(px(14.))
        .border_1()
        .border_color(rgba(0xFFFFFF26))
        .bg(rgba(0x00000000))
        .text_color(rgb(MUTED))
        .text_size(px(10.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0xFFFFFF0D)).text_color(rgb(TEXT)))
}

fn primary_button(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(32.))
        .px(px(14.))
        .rounded(px(16.))
        .bg(rgb(ION))
        .text_color(rgb(0x061210))
        .text_size(px(11.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0x7CEAD8)))
}

fn quiet_button(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .text_size(px(11.))
        .text_color(rgb(MUTED))
        .hover(|style| style.text_color(rgb(TEXT)))
}

fn icon_button(id: &'static str, glyph: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(22.))
        .rounded(px(5.))
        .text_color(rgb(FAINT))
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0xFFFFFF0D)).text_color(rgb(TEXT)))
        .child(glyph)
}

fn micro_label_static(text: String) -> impl IntoElement {
    div()
        .text_size(px(9.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(rgb(FAINT))
        .child(text)
}

fn section_label(text: &'static str) -> impl IntoElement {
    micro_label(text)
}

fn hairline() -> impl IntoElement {
    div().h(px(1.)).w_full().bg(rgba(0xFFFFFF14))
}

fn floating_shadow(y: f32, blur: f32, alpha: u32) -> Vec<BoxShadow> {
    vec![
        BoxShadow::new(px(0.), px(y), rgba(alpha).into())
            .blur_radius(px(blur))
            .spread_radius(px(0.)),
    ]
}

fn info_row(label: &str, value: &str, mono: bool) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(div().text_size(px(10.5)).text_color(rgb(FAINT)).child(label.to_owned()))
        .child(
            div()
                .text_size(px(10.5))
                .text_color(rgb(TEXT))
                .when(mono, |this| this.font_family("Consolas"))
                .child(value.to_owned()),
        )
}

fn platform_icon(platform: &str, color: u32) -> AnyElement {
    let stroke = rgb(color);
    match platform {
        "mac" => div()
            .w(px(17.))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w(px(14.))
                    .h(px(9.))
                    .rounded(px(1.5))
                    .border_1()
                    .border_color(stroke),
            )
            .child(div().w(px(18.)).h(px(1.5)).rounded(px(1.)).bg(stroke).mt(px(1.)))
            .into_any_element(),
        "iphone" => div()
            .w(px(17.))
            .flex_none()
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(8.))
                    .h(px(14.))
                    .rounded(px(2.5))
                    .border_1()
                    .border_color(stroke),
            )
            .into_any_element(),
        "ipad" => div()
            .w(px(17.))
            .flex_none()
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(11.))
                    .h(px(15.))
                    .rounded(px(2.))
                    .border_1()
                    .border_color(stroke),
            )
            .into_any_element(),
        _ => div()
            .w(px(17.))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w(px(14.))
                    .h(px(9.))
                    .rounded(px(1.5))
                    .border_1()
                    .border_color(stroke),
            )
            .child(div().w(px(5.)).h(px(1.5)).bg(stroke))
            .child(div().w(px(9.)).h(px(1.)).bg(stroke))
            .into_any_element(),
    }
}

fn toggle_switch(on: bool) -> impl IntoElement {
    div()
        .w(px(28.))
        .h(px(16.))
        .rounded(px(8.))
        .bg(if on { rgb(ION) } else { rgba(0xFFFFFF1F) })
        .flex()
        .items_center()
        .when(on, |this| this.justify_end())
        .when(!on, |this| this.justify_start())
        .px(px(2.))
        .child(div().size(px(12.)).rounded(px(6.)).bg(rgb(if on { 0xE9FFFB } else { 0xC8D0D8 })))
}

#[derive(Clone)]
struct DragState {
    id: String,
    start: Point<Pixels>,
    base_x: f64,
    base_y: f64,
}

pub struct AppView {
    backend: Arc<AppState>,
    status: Status,
    layout: LayoutSettings,
    selected_id: Option<String>,
    pairing_open: bool,
    activity_open: bool,
    activity_lines: Vec<LogLine>,
    notice: Option<String>,
    notice_at: Option<Instant>,
    left_collapsed: bool,
    right_collapsed: bool,
    drag: Option<DragState>,
    canvas_scale: f64,
    auto_edge_started: bool,
    tray_rx: Receiver<TrayEvent>,
    host_input: Entity<TextInput>,
    link_input: Entity<TextInput>,
    file_input: Entity<TextInput>,
    pairing_tab: &'static str,
    forget_armed: bool,
    qr_cache: Option<(String, Arc<Image>)>,
    copied_at: Option<Instant>,
    confirmed: bool,
    brand_image: Arc<Image>,
    starfield_image: Arc<Image>,
}

impl AppView {
    pub fn new(
        backend: Arc<AppState>,
        tray_rx: Receiver<TrayEvent>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let status = engine::status(&backend);
        let layout = crate::state::load_layout();
        let prefs = load_prefs();
        let host_input = cx.new(|cx| TextInput::new("Automatic (LAN address)", cx));
        let link_input = cx.new(|cx| TextInput::new("meshlink://pair?v=1&h=...", cx));
        let file_input = cx.new(|cx| TextInput::new("C:\\path\\to\\file.zip", cx));
        let brand_image = image_asset(include_bytes!("../assets/brand.png"), 0x4252_414E_4400_0001);
        let starfield_image = image_asset(include_bytes!("../assets/starfield.png"), 0x5354_4152_4649_454c);

        window.on_window_should_close(cx, |_window, _cx| {
            hide_main_window();
            false
        });
        if cfg!(windows) {
            window.resize(size(px(1200.), px(780.)));
        }

        Self {
            backend,
            status,
            layout,
            selected_id: None,
            pairing_open: false,
            activity_open: false,
            activity_lines: Vec::new(),
            notice: None,
            notice_at: None,
            left_collapsed: prefs.left_collapsed,
            right_collapsed: prefs.right_collapsed,
            drag: None,
            canvas_scale: 1.0,
            auto_edge_started: false,
            tray_rx,
            host_input,
            link_input,
            file_input,
            pairing_tab: "target",
            forget_armed: false,
            qr_cache: None,
            copied_at: None,
            confirmed: false,
            brand_image,
            starfield_image,
        }
    }

    pub fn start_polling(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(280))
                    .await;
                let updated = this.update(cx, |view, cx| view.refresh(cx));
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn set_notice(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = Some(message.into());
        self.notice_at = Some(Instant::now());
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let mut changed = false;
        while let Ok(event) = self.tray_rx.try_recv() {
            match event {
                TrayEvent::OpenWindow => show_main_window(),
                TrayEvent::Quit => {
                    engine::shutdown(&self.backend);
                    cx.quit();
                    return;
                }
            }
        }

        engine::cleanup(&self.backend);
        let next = engine::status(&self.backend);
        let mac_changed = match (&self.status.mac, &next.mac) {
            (Some(a), Some(b)) => {
                a.device_id != b.device_id
                    || a.name != b.name
                    || a.kind != b.kind
                    || a.online != b.online
            }
            (None, None) => false,
            _ => true,
        };
        let peers_changed = self.status.peers.len() != next.peers.len()
            || self
                .status
                .peers
                .iter()
                .zip(next.peers.iter())
                .any(|(a, b)| {
                    a.device_id != b.device_id || a.online != b.online || a.name != b.name
                });
        let monitors_changed = self.status.monitors.len() != next.monitors.len()
            || self
                .status
                .monitors
                .iter()
                .zip(next.monitors.iter())
                .any(|(a, b)| {
                    a.id != b.id
                        || a.x != b.x
                        || a.y != b.y
                        || a.width != b.width
                        || a.height != b.height
                });
        if self.status.name != next.name
            || self.status.target_running != next.target_running
            || self.status.edge_running != next.edge_running
            || self.status.edge_side != next.edge_side
            || self.status.engine_present != next.engine_present
            || monitors_changed
            || peers_changed
            || mac_changed
            || self.status.pairing.phase != next.pairing.phase
            || self.status.pairing.kind != next.pairing.kind
            || self.status.pairing.sas != next.pairing.sas
            || self.status.pairing.link != next.pairing.link
            || self.status.pairing.message != next.pairing.message
            || self.status.last_line != next.last_line
            || self.status.launch_at_login != next.launch_at_login
        {
            changed = true;
        }
        self.status = next;

        if let Some(link) = self.status.pairing.link.clone() {
            if self
                .qr_cache
                .as_ref()
                .is_none_or(|(cached, _)| *cached != link)
            {
                if let Some(image) = qr_asset(&link) {
                    self.qr_cache = Some((link, image));
                }
            }
        }

        if let Some(reconciled) = reconcile_layout(&self.layout, &self.status, false) {
            self.layout = reconciled;
            self.layout.revision = now_ms();
            changed = true;
        }
        let plates = build_plates(&self.status, &self.layout);
        if self.selected_id.is_none() && !plates.is_empty() {
            self.selected_id = plates
                .iter()
                .find(|plate| plate.primary)
                .or_else(|| plates.first())
                .map(|plate| plate.id.clone());
            changed = true;
        }
        if let Some(id) = &self.selected_id {
            if !plates.iter().any(|plate| &plate.id == id) {
                self.selected_id = None;
            }
        }

        let placement = compute_edge(&plates, &self.status.monitors);
        let effective_side = if self.layout.edge_override != "auto" {
            self.layout.edge_override.clone()
        } else {
            placement.side.to_owned()
        };
        if !self.status.edge_running && self.layout.resolved_side != effective_side {
            self.layout.resolved_side = effective_side.clone();
            self.layout.revision = now_ms();
            let _ = crate::state::save_layout(&self.layout);
        }
        if !self.auto_edge_started
            && self.status.engine_present
            && self
                .status
                .mac
                .as_ref()
                .is_some_and(|mac| mac.kind == "target")
            && !plates.is_empty()
        {
            if self.status.edge_running {
                self.auto_edge_started = true;
            } else {
                self.auto_edge_started = true;
                let backend = self.backend.clone();
                let side = effective_side.clone();
                let boundary = placement.boundary_x;
                std::thread::spawn(move || {
                    if let Err(error) = engine::start_edge(&backend, &side, boundary) {
                        backend.log("app", &error);
                    }
                });
                changed = true;
            }
        }

        if self.activity_open {
            self.activity_lines = engine::all_activity(&self.backend);
        }
        if self
            .notice_at
            .is_some_and(|at| at.elapsed() > Duration::from_secs(8))
        {
            self.notice = None;
            self.notice_at = None;
            changed = true;
        }
        if self
            .copied_at
            .is_some_and(|at| at.elapsed() > Duration::from_millis(1600))
        {
            self.copied_at = None;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    fn start_target(&mut self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        std::thread::spawn(move || {
            if let Err(error) = engine::start_target(&backend) {
                backend.log("app", &error);
            }
        });
        self.set_notice("Starting target.", cx);
    }

    fn stop_target(&mut self) {
        let backend = self.backend.clone();
        std::thread::spawn(move || engine::stop_target(&backend));
    }

    fn toggle_left(&mut self, cx: &mut Context<Self>) {
        self.left_collapsed = !self.left_collapsed;
        save_prefs(&UiPrefs {
            left_collapsed: self.left_collapsed,
            right_collapsed: self.right_collapsed,
        });
        cx.notify();
    }

    fn toggle_right(&mut self, cx: &mut Context<Self>) {
        self.right_collapsed = !self.right_collapsed;
        save_prefs(&UiPrefs {
            left_collapsed: self.left_collapsed,
            right_collapsed: self.right_collapsed,
        });
        cx.notify();
    }

    fn arrange(&mut self, cx: &mut Context<Self>) {
        if let Some(reconciled) = reconcile_layout(&self.layout, &self.status, true) {
            self.layout = reconciled;
            self.layout.revision = now_ms();
            let _ = crate::state::save_layout(&self.layout);
        }
        cx.notify();
    }

    fn open_pairing(&mut self, cx: &mut Context<Self>) {
        self.pairing_open = true;
        self.confirmed = false;
        if let Some(kind) = self.status.pairing.kind {
            self.pairing_tab = kind;
        }
        cx.notify();
    }

    fn close_pairing(&mut self, cx: &mut Context<Self>) {
        engine::cancel_pairing(&self.backend);
        self.pairing_open = false;
        self.refresh(cx);
        cx.notify();
    }

    fn start_pairing(&mut self, cx: &mut Context<Self>) {
        let host = self.host_input.read(cx).value().trim().to_owned();
        let host = if host.is_empty() { None } else { Some(host) };
        match engine::start_pairing(&self.backend, host) {
            Ok(()) => self.refresh(cx),
            Err(error) => self.set_notice(error, cx),
        }
    }

    fn pair_with_link(&mut self, cx: &mut Context<Self>) {
        let link = self.link_input.read(cx).value().trim().to_owned();
        if link.is_empty() {
            self.set_notice("Paste the Mac's pairing link first.", cx);
            return;
        }
        match engine::pair_with_link(&self.backend, &link) {
            Ok(()) => self.refresh(cx),
            Err(error) => self.set_notice(error, cx),
        }
    }

    fn confirm_pairing(&mut self, cx: &mut Context<Self>) {
        match engine::confirm_pairing(&self.backend) {
            Ok(()) => {
                self.confirmed = true;
                self.refresh(cx);
            }
            Err(error) => self.set_notice(error, cx),
        }
    }

    fn copy_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(link) = &self.status.pairing.link {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()));
            self.copied_at = Some(Instant::now());
            window.play_system_bell();
            cx.notify();
        }
    }

    fn paste_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let trimmed = text.trim().to_owned();
            self.link_input.update(cx, |input, cx| {
                input.set_value(&trimmed, window, cx);
            });
        } else {
            self.set_notice("Clipboard is empty.", cx);
        }
    }

    fn send_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.file_input.read(cx).value().trim().to_owned();
        if path.is_empty() {
            self.set_notice("Choose a file path first.", cx);
            return;
        }
        match engine::send_file(&self.backend, &path) {
            Ok(()) => {
                self.file_input.update(cx, |input, cx| {
                    input.set_value("", window, cx);
                });
                self.set_notice("Sending file to the Mac.", cx);
            }
            Err(error) => self.set_notice(error, cx),
        }
    }

    fn unpair(&mut self, device_id: &str, cx: &mut Context<Self>) {
        match engine::unpair(&self.backend, device_id) {
            Ok(()) => {
                self.selected_id = None;
                self.forget_armed = false;
                self.refresh(cx);
            }
            Err(error) => self.set_notice(error, cx),
        }
    }

    fn render_titlebar(
        &mut self,
        engine_present: bool,
        target_live: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(TITLEBAR_HEIGHT))
            .w_full()
            .flex_none()
            .rounded(px(18.))
            .border_1()
            .border_color(rgba(0xFFFFFF14))
            .bg(rgba(0x0A0E14F2))
            .shadow(floating_shadow(5., 18., 0x0000004D))
            .pl(px(16.))
            .pr(px(10.))
            .child(
                div()
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .h_full()
                    .pr(px(14.))
                    .child(
                        img(self.brand_image.clone())
                            .size(px(24.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(rgba(0xFFFFFF14)),
                    )
                    .child(
                        div()
                            .font_family("Georgia")
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(19.))
                            .text_color(rgb(TEXT))
                            .child("meshlink"),
                    ),
            )
            .child(div().window_control_area(WindowControlArea::Drag).flex_1().h_full())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        base_button("title-pair")
                            .h(px(28.))
                            .px(px(11.))
                            .rounded(px(14.))
                            .child("+  Pair")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _window, cx| {
                                this.open_pairing(cx);
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .h(px(28.))
                            .px(px(11.))
                            .rounded(px(14.))
                            .border_1()
                            .border_color(rgba(0xFFFFFF14))
                            .child(status_dot(engine_present, target_live))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(rgb(MUTED))
                                    .child("This PC"),
                            )
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(9.))
                                    .text_color(rgb(FAINT))
                                    .child(if self.status.device_id.is_empty() {
                                        "identity".to_owned()
                                    } else {
                                        self.status.device_id[..self.status.device_id.len().min(8)].to_owned()
                                    }),
                            ),
                    )
                    .child(
                        icon_button("win-min", "–").on_click(cx.listener(
                            |_this, _: &gpui::ClickEvent, window, _cx| {
                                window.minimize_window();
                            },
                        )),
                    )
                    .child(
                        icon_button("win-max", "□").on_click(cx.listener(
                            |_this, _: &gpui::ClickEvent, window, _cx| {
                                window.zoom_window();
                            },
                        )),
                    )
                    .child(
                        icon_button("win-close", "×").on_click(cx.listener(
                            |_this, _: &gpui::ClickEvent, _window, _cx| {
                                hide_main_window();
                            },
                        )),
                    ),
            )
    }

    fn render_sidebar(
        &mut self,
        plates: &[Plate],
        engine_present: bool,
        target_live: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut sidebar = div()
            .w(px(SIDEBAR_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .rounded(px(CARD_RADIUS))
            .border_1()
            .border_color(rgba(0xFFFFFF14))
            .bg(rgba(0x0A0E14F5))
            .shadow(floating_shadow(10., 28., 0x00000059))
            .overflow_hidden();

        sidebar = sidebar
            .child(
                div()
                    .px(px(20.))
                    .pt(px(24.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(micro_label("THIS PC"))
                            .child(
                                icon_button("collapse-left", "◧")
                                    .size(px(20.))
                                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                        this.toggle_left(cx);
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(5.))
                            .font_family("Georgia")
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(20.))
                            .text_color(rgb(TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(self.status.name.clone()),
                    )
                    .child(
                        div()
                            .mt(px(6.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(11.))
                            .text_color(rgb(MUTED))
                            .child(status_dot(engine_present, target_live))
                            .child(if !engine_present {
                                "Engine missing"
                            } else if target_live {
                                "Target live"
                            } else {
                                "Target stopped"
                            }),
                    )
                    .child(
                        div()
                            .mt(px(6.))
                            .font_family("Consolas")
                            .text_size(px(9.))
                            .text_color(rgb(FAINT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(if self.status.device_id.is_empty() {
                                "identity appears after the target starts".to_owned()
                            } else {
                                self.status.device_id.clone()
                            }),
                    ),
            )
            .child(
                div()
                    .mx(px(20.))
                    .my(px(20.))
                    .child(hairline()),
            )
            .child(div().px(px(20.)).child(micro_label("DEVICES")));

        let mut screen_list = div().flex().flex_col().gap(px(2.)).mt(px(8.)).px(px(10.));
        for (index, plate) in plates.iter().enumerate() {
            let is_selected = self.selected_id.as_deref() == Some(plate.id.as_str());
            let id = plate.id.clone();
            let icon_color = if is_selected { ION } else { MUTED };
            let trailing = if plate.kind == "mac" {
                if plate.online { "online" } else { "idle" }
            } else if plate.online {
                "online"
            } else {
                "idle"
            };
            screen_list = screen_list.child(
                div()
                    .id(("screen-row", index))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .h(px(33.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(is_selected, |this| this.bg(rgba(0xFFFFFF0D)))
                    .hover(|style| style.bg(rgba(0xFFFFFF0A)))
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _: &gpui::ClickEvent, _w, cx| {
                            this.selected_id = Some(id.clone());
                            this.forget_armed = false;
                            cx.notify();
                        }
                    }))
                    .child(platform_icon(&plate.platform, icon_color))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(12.5))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(rgb(TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(plate.name.clone()),
                    )
                    .child(div().text_size(px(9.5)).text_color(rgb(FAINT)).child(trailing)),
            );
        }
        if plates.is_empty() {
            screen_list = screen_list.child(
                div()
                    .px(px(10.))
                    .text_size(px(10.5))
                    .text_color(rgb(FAINT))
                    .child("No displays reported."),
            );
        }
        sidebar = sidebar.child(screen_list);

        let paired_peers: Vec<_> = self
            .status
            .peers
            .iter()
            .filter(|peer| {
                self.status
                    .mac
                    .as_ref()
                    .is_none_or(|mac| mac.device_id != peer.device_id)
            })
            .collect();
        if !paired_peers.is_empty() {
            sidebar = sidebar.child(
                div()
                    .px(px(20.))
                    .mt(px(24.))
                    .child(micro_label("PAIRED")),
            );
            let mut paired_list = div().flex().flex_col().gap(px(2.)).mt(px(8.)).px(px(10.));
            for (index, peer) in paired_peers.iter().enumerate() {
                paired_list = paired_list.child(
                    div()
                        .id(("peer-row", index))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .h(px(33.))
                        .px(px(10.))
                        .child(platform_icon(
                            &peer.platform,
                            if peer.online { ION } else { MUTED },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(12.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(TEXT))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(peer.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(FAINT))
                                .child(if peer.online { "online" } else { "paired" }),
                        ),
                );
            }
            sidebar = sidebar.child(paired_list);
        }

        sidebar = sidebar
            .child(div().flex_1().min_h(px(12.)))
            .child(
                div()
                    .px(px(20.))
                    .pb(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(micro_label("STARTUP"))
                    .child(
                        div()
                            .id("startup-toggle")
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                let next = !this.status.launch_at_login;
                                match crate::startup::set_enabled(next) {
                                    Ok(()) => {
                                        this.status.launch_at_login = next;
                                        cx.notify();
                                    }
                                    Err(error) => this.set_notice(error, cx),
                                }
                            }))
                            .child(toggle_switch(self.status.launch_at_login))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(rgb(MUTED))
                                    .child("Launch at login"),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(20.))
                    .pb(px(18.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(micro_label("ENGINE"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(11.))
                            .text_color(rgb(MUTED))
                            .child(dot(if engine_present { ION } else { CORAL }))
                            .child("meshlinkd")
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(rgb(FAINT))
                                    .child(if engine_present { "ready" } else { "missing" }),
                            ),
                    ),
            );

        sidebar
    }

    fn render_inspector(
        &mut self,
        plates: &[Plate],
        bridges: &[Bridge],
        selected: Option<&Plate>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut inspector = div()
            .w(px(INSPECTOR_WIDTH))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .rounded(px(CARD_RADIUS))
            .border_1()
            .border_color(rgba(0xFFFFFF14))
            .bg(rgba(0x0A0E14F5))
            .shadow(floating_shadow(10., 28., 0x00000059))
            .px(px(22.))
            .pt(px(24.))
            .overflow_hidden();

        inspector = inspector.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(micro_label("SCREEN"))
                .child(
                    icon_button("collapse-right", "◨")
                        .size(px(20.))
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.toggle_right(cx);
                        })),
                ),
        );

        let Some(selected) = selected else {
            return inspector.child(
                div()
                    .mt(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child("Select a screen."),
            );
        };

        let is_mac = selected.kind == "mac";
        let mac_target = is_mac
            && self
                .status
                .mac
                .as_ref()
                .is_some_and(|mac| mac.kind == "target");

        inspector = inspector
            .child(
                div()
                    .mt(px(7.))
                    .font_family("Georgia")
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(px(21.))
                    .text_color(rgb(TEXT))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(selected.name.clone()),
            )
            .child(
                div()
                    .mt(px(5.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .child(micro_label_static(platform_label(&selected.platform).to_uppercase()))
                    .child(div().text_size(px(9.5)).text_color(rgb(FAINT)).child("·"))
                    .child(
                        div()
                            .font_family("Consolas")
                            .text_size(px(9.5))
                            .text_color(rgb(FAINT))
                            .child(if is_mac {
                                format!(
                                    "{} × {}",
                                    self.layout.mac_width, self.layout.mac_height
                                )
                            } else {
                                self.status
                                    .monitors
                                    .iter()
                                    .find(|monitor| {
                                        layout::monitor_plate_id(&monitor.id) == selected.id
                                    })
                                    .map(|monitor| format!("{} × {}", monitor.width, monitor.height))
                                    .unwrap_or_else(|| selected.detail.clone())
                            }),
                    ),
            )
            .child(div().my(px(20.)).child(hairline()));

        // Bridge
        inspector = inspector.child(micro_label("BRIDGE"));
        let selected_bridges: Vec<&Bridge> = bridges
            .iter()
            .filter(|bridge| bridge.a_id == selected.id || bridge.b_id == selected.id)
            .collect();
        if let Some(bridge) = selected_bridges.first() {
            let neighbor_id = if bridge.a_id == selected.id {
                &bridge.b_id
            } else {
                &bridge.a_id
            };
            if let Some(neighbor) = plates.iter().find(|plate| &plate.id == neighbor_id) {
                let facing = if bridge.vertical {
                    if selected.x < neighbor.x { "Right edge" } else { "Left edge" }
                } else if selected.y < neighbor.y {
                    "Bottom edge"
                } else {
                    "Top edge"
                };
                inspector = inspector.child(
                    div()
                        .mt(px(9.))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(ION))
                                .child(facing),
                        )
                        .child(div().text_size(px(11.5)).text_color(rgb(FAINT)).child("to"))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(TEXT))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(neighbor.name.clone()),
                        ),
                );
            }
        } else {
            inspector = inspector.child(
                div()
                    .mt(px(9.))
                    .text_size(px(11.5))
                    .text_color(rgb(MUTED))
                    .line_height(px(17.))
                    .child("No bridge. Dock this screen against another edge."),
            );
        }

        if mac_target {
            let mac_address = self.status.mac.as_ref().and_then(|mac| mac.address.clone());
            inspector = inspector
                .child(div().my(px(20.)).child(hairline()))
                .child(micro_label("EDGE"))
                .child(
                    div()
                        .mt(px(9.))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .child(dot(if self.status.edge_running { ION } else { FAINT }))
                        .child(if self.status.edge_running {
                            div()
                                .text_size(px(11.5))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(rgb(TEXT))
                                .child(format!("Edge live on the {} edge", self.status.edge_side))
                        } else {
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(MUTED))
                                .child("Waiting for the Mac…")
                        }),
                )
                .child(div().my(px(20.)).child(hairline()))
                .child(micro_label("FILES"))
                .child(
                    div()
                        .mt(px(9.))
                        .w_full()
                        .h(px(32.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(16.))
                        .border_1()
                        .border_color(rgba(0xFFFFFF14))
                        .bg(rgba(0xFFFFFF05))
                        .text_color(rgb(TEXT))
                        .child(self.file_input.clone()),
                )
                .child(
                    div().mt(px(9.)).child(
                        base_button("send-file")
                            .h(px(30.))
                            .w_full()
                            .rounded(px(15.))
                            .when(!self.status.edge_running, |this| this.opacity(0.45))
                            .child("Send file")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                                if this.status.edge_running {
                                    this.send_file(window, cx);
                                }
                            })),
                    ),
                )
                .child(
                    div()
                        .mt(px(7.))
                        .text_size(px(10.))
                        .text_color(rgb(FAINT))
                        .child("The Mac writes received files to Downloads/meshlink."),
                )
                .child(div().my(px(20.)).child(hairline()))
                .child(micro_label("SCREEN"))
                .child(
                    div().mt(px(9.)).child(
                        base_button("show-screen")
                            .h(px(30.))
                            .w_full()
                            .rounded(px(15.))
                            .child("Show screen")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.set_notice("Screen view is not wired into the GPUI shell yet.", cx);
                            })),
                    ),
                );
            if let Some(address) = mac_address {
                inspector = inspector
                    .child(div().my(px(20.)).child(hairline()))
                    .child(micro_label("TARGET"))
                    .child(
                        div()
                            .mt(px(7.))
                            .font_family("Consolas")
                            .text_size(px(9.))
                            .text_color(rgb(MUTED))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(address),
                    );
            }
        }

        if is_mac {
            if let Some(mac) = &self.status.mac {
                if !mac_target {
                    inspector = inspector
                        .child(div().my(px(20.)).child(hairline()))
                        .child(micro_label("ROLE"))
                        .child(
                            div()
                                .mt(px(9.))
                                .text_size(px(11.5))
                                .text_color(rgb(MUTED))
                                .line_height(px(17.))
                                .child("The Mac controls this PC. Edge capture runs on the Mac."),
                        );
                }
                let device_id = mac.device_id.clone();
                inspector = inspector
                    .child(div().flex_1().min_h(px(16.)))
                    .child(hairline())
                    .child(div().mt(px(20.)).child(micro_label("IDENTITY")))
                    .child(
                        div()
                            .mt(px(7.))
                            .font_family("Consolas")
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child(group_id(&mac.device_id.chars().take(16).collect::<String>())),
                    )
                    .child(
                        div().mt(px(9.)).child(
                            quiet_button("forget-mac")
                                .when(self.forget_armed, |this| this.text_color(rgb(CORAL)))
                                .child(if self.forget_armed {
                                    "Confirm removal"
                                } else {
                                    "Forget this Mac"
                                })
                                .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _w, cx| {
                                    if this.forget_armed {
                                        this.unpair(&device_id, cx);
                                    } else {
                                        this.forget_armed = true;
                                        cx.notify();
                                    }
                                })),
                        ),
                    );
            }
        }
        inspector
    }

    fn render_canvas(
        &mut self,
        plates: &[Plate],
        bridges: &[Bridge],
        scale: f64,
        offset_x: f64,
        offset_y: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let to_screen = |x: f64, y: f64| -> (f32, f32) {
            ((offset_x + x * scale) as f32, (offset_y + y * scale) as f32)
        };
        let mut canvas_view = div()
            .id("canvas-view")
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .size_full()
            .overflow_hidden()
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _window, cx| {
                let Some(drag) = this.drag.clone() else {
                    return;
                };
                let scale = if this.canvas_scale > 0.0 {
                    this.canvas_scale
                } else {
                    1.0
                };
                let dx = f64::from(event.position.x - drag.start.x) / scale;
                let dy = f64::from(event.position.y - drag.start.y) / scale;
                let plates = build_plates(&this.status, &this.layout);
                let Some(plate) = plates.iter().find(|plate| plate.id == drag.id).cloned() else {
                    return;
                };
                let proposed = Plate {
                    x: drag.base_x + dx,
                    y: drag.base_y + dy,
                    ..plate.clone()
                };
                let others: Vec<Plate> = plates
                    .iter()
                    .filter(|other| other.id != plate.id)
                    .cloned()
                    .collect();
                let snapped = snap_plate(&proposed, &others, 14.0 / scale, 28.0 / scale);
                let (nx, ny) = snapped
                    .map(|(x, y, _)| (x, y))
                    .unwrap_or((proposed.x, proposed.y));
                let nx = (nx * 100.0).round() / 100.0;
                let ny = (ny * 100.0).round() / 100.0;
                if let Some(point) = this.layout.positions.get_mut(&drag.id) {
                    if point.x == nx && point.y == ny {
                        return;
                    }
                    point.x = nx;
                    point.y = ny;
                } else {
                    this.layout
                        .positions
                        .insert(drag.id.clone(), DataPoint { x: nx, y: ny });
                }
                this.layout.revision = now_ms();
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseUpEvent, _window, cx| {
                    if this.drag.take().is_some() {
                        let _ = crate::state::save_layout(&this.layout);
                        cx.notify();
                    }
                }),
            );

        // Plates, matching the Swift PlateView: rounded module, gradient body,
        // top highlight, floating shadow, serif title and bottom metadata line.
        for (index, plate) in plates.iter().enumerate() {
            let (px_x, px_y) = to_screen(plate.x, plate.y);
            let plate_w = (plate.width * scale) as f32;
            let plate_h = (plate.height * scale) as f32;
            let is_selected = self.selected_id.as_deref() == Some(plate.id.as_str());
            let is_mac = plate.kind == "mac";
            let id_for_click = plate.id.clone();
            let id_for_down = plate.id.clone();
            let base_x = plate.x;
            let base_y = plate.y;
            let mut shadow = vec![
                BoxShadow::new(px(0.), px(9.), rgba(0x00000052).into())
                    .blur_radius(px(15.))
                    .spread_radius(px(0.)),
            ];
            if is_selected {
                shadow.push(
                    BoxShadow::new(px(0.), px(0.), rgba(0x5FE3CE1F).into())
                        .blur_radius(px(22.))
                        .spread_radius(px(0.)),
                );
            }
            let mut plate_el = div()
                .id(("plate", index))
                .absolute()
                .left(px(px_x))
                .top(px(px_y))
                .w(px(plate_w.max(48.0)))
                .h(px(plate_h.max(36.0)))
                .rounded(px(16.))
                .border_1()
                .border_color(if is_selected {
                    rgba(0x5FE3CED9)
                } else {
                    rgba(0xFFFFFF14)
                })
                .bg(linear_gradient(
                    180.,
                    linear_color_stop(rgb(PLATE_TOP), 0.),
                    linear_color_stop(rgb(PLATE_BOTTOM), 1.),
                ))
                .shadow(shadow)
                .cursor_move()
                .overflow_hidden()
                .when(!plate.online, |this| this.opacity(0.55))
                .on_click(cx.listener({
                    let id = id_for_click.clone();
                    move |this, _: &gpui::ClickEvent, _w, cx| {
                        this.selected_id = Some(id.clone());
                        this.forget_armed = false;
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener({
                        let id = id_for_down.clone();
                        move |this, event: &gpui::MouseDownEvent, _w, cx| {
                            this.selected_id = Some(id.clone());
                            this.forget_armed = false;
                            this.drag = Some(DragState {
                                id: id.clone(),
                                start: event.position,
                                base_x,
                                base_y,
                            });
                            cx.notify();
                        }
                    }),
                );

            plate_el = plate_el.child(
                div()
                    .absolute()
                    .left(px(14.))
                    .right(px(14.))
                    .top(px(1.))
                    .h(px(1.))
                    .bg(linear_gradient(
                        90.,
                        linear_color_stop(rgba(0xFFFFFF29), 0.0),
                        linear_color_stop(rgba(0xFFFFFF00), 1.0),
                    )),
            );

            if plate_h > 74.0 {
                plate_el = plate_el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(px(14.))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(7.))
                                .child(
                                    div()
                                        .flex_1()
                                        .font_family("Georgia")
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_size(px((plate_w * 0.085).clamp(12., 15.)))
                                        .text_color(rgb(TEXT))
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .child(plate.name.clone()),
                                )
                                .child(
                                    div()
                                        .size(px(4.5))
                                        .rounded(px(2.5))
                                        .bg(rgb(if plate.online { ION } else { FAINT }))
                                        .flex_none(),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(9.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(FAINT))
                                        .child(if is_mac { "MACOS" } else { "WINDOWS" }),
                                )
                                .child(div().w(px(12.)).h(px(1.)).bg(rgba(0xFFFFFF14)))
                                .child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px((plate_w * 0.06).clamp(7.5, 9.)))
                                        .text_color(rgb(MUTED))
                                        .child(plate.detail.clone()),
                                ),
                        ),
                );
            } else {
                plate_el = plate_el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .font_family("Georgia")
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_size(px(11.))
                                .text_color(rgb(TEXT))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child(plate.name.clone()),
                        )
                        .child(
                            div()
                                .size(px(4.))
                                .rounded(px(2.))
                                .bg(rgb(if plate.online { ION } else { FAINT })),
                        ),
                );
            }
            canvas_view = canvas_view.child(plate_el);
        }

        // Bridges: 9 px glow, 1.5 px ion core, glowing node and LINK capsule.
        for bridge in bridges {
            let (sx, sy) = to_screen(bridge.start_x, bridge.start_y);
            let (ex, ey) = to_screen(bridge.end_x, bridge.end_y);
            let (mid_x, mid_y) = to_screen(bridge.mid_x, bridge.mid_y);
            if bridge.vertical {
                let top = sy.min(ey);
                let height = (sy - ey).abs().max(2.0);
                canvas_view = canvas_view
                    .child(
                        div()
                            .absolute()
                            .left(px(sx - 4.5))
                            .top(px(top))
                            .w(px(9.))
                            .h(px(height))
                            .bg(rgba(0x5FE3CE29)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(sx - 0.75))
                            .top(px(top))
                            .w(px(1.5))
                            .h(px(height))
                            .bg(rgba(0x5FE3CEE6)),
                    );
            } else {
                let left = sx.min(ex);
                let width = (sx - ex).abs().max(2.0);
                canvas_view = canvas_view
                    .child(
                        div()
                            .absolute()
                            .left(px(left))
                            .top(px(sy - 4.5))
                            .w(px(width))
                            .h(px(9.))
                            .bg(rgba(0x5FE3CE29)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(left))
                            .top(px(sy - 0.75))
                            .w(px(width))
                            .h(px(1.5))
                            .bg(rgba(0x5FE3CEE6)),
                    );
            }
            canvas_view = canvas_view
                .child(
                    div()
                        .absolute()
                        .left(px(mid_x - 7.))
                        .top(px(mid_y - 7.))
                        .size(px(14.))
                        .rounded(px(7.))
                        .bg(rgba(0x5FE3CE1F)),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(mid_x - 2.5))
                        .top(px(mid_y - 2.5))
                        .size(px(5.))
                        .rounded(px(2.5))
                        .bg(rgb(ION)),
                );
            let (cap_cx, cap_cy) = (mid_x, mid_y);
            canvas_view = canvas_view.child(
                div()
                    .absolute()
                    .left(px(cap_cx - 24.0))
                    .top(px(cap_cy - 8.5))
                    .w(px(48.))
                    .h(px(17.))
                    .rounded(px(8.5))
                    .border_1()
                    .border_color(rgba(0x5FE3CE73))
                    .bg(rgba(0x06080CEB))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(7.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgba(0x5FE3CEE6))
                    .child("LINK"),
            );
        }

        if plates.len() < 2 {
            canvas_view = canvas_view.child(
                div()
                    .absolute()
                    .bottom(px(72.))
                    .left(px(0.))
                    .right(px(0.))
                    .flex()
                    .justify_center()
                    .text_size(px(11.))
                    .text_color(rgb(FAINT))
                    .child("Pair another device to bridge its edge."),
            );
        }
        canvas_view.into_any_element()
    }

    fn render_pairing(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pairing = self.status.pairing.clone();
        let idle = pairing.phase == "idle";
        let is_target = pairing.kind.unwrap_or(self.pairing_tab) == "target";
        let subtitle = if idle {
            if is_target {
                "Show a code from this PC."
            } else {
                "Use a code from the Mac."
            }
        } else if is_target {
            "Keep this window open until the device confirms."
        } else {
            "Keep this window open until the Mac confirms."
        };

        let mut panel = div()
            .flex()
            .flex_col()
            .w(px(420.))
            .max_h(px(700.))
            .rounded(px(24.))
            .border_1()
            .border_color(rgba(0xFFFFFF1A))
            .bg(rgba(0x0A0E14FA))
            .shadow(floating_shadow(18., 48., 0x00000080))
            .p(px(24.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .font_family("Georgia")
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_size(px(22.))
                                    .text_color(rgb(TEXT))
                                    .child("Pair a device"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child(subtitle),
                            ),
                    )
                    .child(icon_button("close-pairing", "×").on_click(cx.listener(
                        |this, _: &gpui::ClickEvent, _w, cx| {
                            this.close_pairing(cx);
                        },
                    ))),
            );

        let mut body = div().mt(px(16.)).flex().flex_col().gap(px(11.));

        if idle {
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        div()
                            .id("tab-target")
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .py(px(8.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(rgb(if is_target { 0x1F6B63 } else { HAIRLINE }))
                            .bg(rgb(if is_target { 0x102C2C } else { PANEL_SOFT }))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.pairing_tab = "target";
                                cx.notify();
                            }))
                            .child(div().text_size(px(11.)).child("This PC as target"))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(rgb(FAINT))
                                    .child("Show a code"),
                            ),
                    )
                    .child(
                        div()
                            .id("tab-controller")
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .py(px(8.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(rgb(if !is_target { 0x1F6B63 } else { HAIRLINE }))
                            .bg(rgb(if !is_target { 0x102C2C } else { PANEL_SOFT }))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.pairing_tab = "controller";
                                cx.notify();
                            }))
                            .child(div().text_size(px(11.)).child("This PC as controller"))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(rgb(FAINT))
                                    .child("Use a Mac link"),
                            ),
                    ),
            );

            if is_target {
                body = body
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .line_height(px(16.))
                            .child("Pair a Mac, iPhone, or iPad with this PC. The six-digit code appears after the other device scans or pastes the link."),
                    )
                    .child(section_label("ADDRESS OVERRIDE"))
                    .child(
                        div()
                            .w_full()
                            .h(px(34.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .bg(rgb(PANEL_RAISED))
                            .text_color(rgb(TEXT))
                            .child(self.host_input.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(FAINT))
                            .child("Set this when the other device reaches the PC over Tailscale or a second network."),
                    )
                    .child(
                        primary_button("show-pairing-code")
                            .h(px(34.))
                            .w_full()
                            .when(!self.status.engine_present, |this| this.opacity(0.45))
                            .child("Show pairing code")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                if this.status.engine_present {
                                    this.start_pairing(cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(FAINT))
                            .child("The target stays live. The pairing listener uses port 47802."),
                    );
            } else {
                body = body
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(rgb(MUTED))
                            .line_height(px(16.))
                            .child("Pair this PC with a Mac so the PC can drive the Mac's screen edge. Paste the Mac's pairing link below."),
                    )
                    .child(section_label("PAIRING LINK"))
                    .child(
                        div()
                            .w_full()
                            .h(px(34.))
                            .px(px(9.))
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .bg(rgb(PANEL_RAISED))
                            .text_color(rgb(TEXT))
                            .child(self.link_input.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                base_button("paste-link")
                                    .h(px(34.))
                                    .child("Paste")
                                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, window, cx| {
                                        this.paste_link(window, cx);
                                    })),
                            )
                            .child(
                                primary_button("connect-link")
                                    .h(px(34.))
                                    .flex_1()
                                    .when(!self.status.engine_present, |this| this.opacity(0.45))
                                    .child("Connect")
                                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                        if this.status.engine_present {
                                            this.pair_with_link(cx);
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(FAINT))
                            .child("Keep both machines on the same LAN or Tailscale network. The Mac must be showing a fresh pairing code."),
                    );
            }
        } else if pairing.phase == "waiting" {
            if is_target {
                if let Some((_, image)) = &self.qr_cache {
                    body = body.child(
                        div().flex().justify_center().child(
                            div()
                                .rounded(px(24.))
                                .border_1()
                                .border_color(rgb(0x2A7D73))
                                .overflow_hidden()
                                .child(img(image.clone()).size(px(236.))),
                        ),
                    );
                } else {
                    body = body.child(
                        div()
                            .h(px(236.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.5))
                            .text_color(rgb(FAINT))
                            .child("Building code…"),
                    );
                }
                if let Some(link) = &pairing.link {
                    body = body.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .p(px(7.))
                            .rounded(px(8.))
                            .bg(rgb(PANEL_RAISED))
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .child(
                                div()
                                    .flex_1()
                                    .font_family("Consolas")
                                    .text_size(px(9.))
                                    .text_color(rgb(MUTED))
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .child(link.clone()),
                            )
                            .child(
                                base_button("copy-link")
                                    .h(px(24.))
                                    .px(px(8.))
                                    .child(if self.copied_at.is_some() {
                                        "Copied"
                                    } else {
                                        "Copy"
                                    })
                                    .on_click(cx.listener(
                                        |this, _: &gpui::ClickEvent, window, cx| {
                                            this.copy_link(window, cx);
                                        },
                                    )),
                            ),
                    );
                }
            } else {
                body = body.child(
                    div()
                        .py(px(28.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(rgb(TEXT))
                                .child("Connecting to the Mac."),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .text_color(rgb(FAINT))
                                .child("Waiting for the Mac."),
                        ),
                );
            }
            body = body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .justify_center()
                        .text_size(px(10.5))
                        .text_color(rgb(MUTED))
                        .child(dot(0x7D8898))
                        .child(if is_target {
                            "Waiting for a device."
                        } else {
                            "Waiting for the Mac."
                        }),
                )
                .child(
                    base_button("cancel-pairing-wait")
                        .h(px(34.))
                        .w_full()
                        .child("Cancel")
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.close_pairing(cx);
                        })),
                );
        } else if pairing.phase == "confirming" {
            if is_target {
                if let Some((_, image)) = &self.qr_cache {
                    body = body.child(
                        div().flex().justify_center().child(
                            div()
                                .rounded(px(24.))
                                .border_1()
                                .border_color(rgb(0x2A7D73))
                                .overflow_hidden()
                                .child(img(image.clone()).size(px(210.))),
                        ),
                    );
                }
            }
            if let Some(sas) = &pairing.sas {
                body = body
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .py(px(6.))
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(27.))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .child(format_sas(sas)),
                            )
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(rgb(FAINT))
                                    .child("Compare this code on both screens."),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(MUTED))
                            .child(if is_target {
                                "Confirm only if this code matches the other device."
                            } else {
                                "Confirm only if this code matches the Mac."
                            }),
                    )
                    .child(
                        primary_button("confirm-pairing")
                            .h(px(34.))
                            .w_full()
                            .when(self.confirmed, |this| this.opacity(0.55))
                            .child(if self.confirmed {
                                "Confirmed"
                            } else {
                                "Codes match"
                            })
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                if !this.confirmed {
                                    this.confirm_pairing(cx);
                                }
                            })),
                    )
                    .child(
                        base_button("cancel-pairing-confirm")
                            .h(px(34.))
                            .w_full()
                            .child("Cancel")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.close_pairing(cx);
                            })),
                    );
            } else {
                body = body
                    .child(
                        div()
                            .py(px(24.))
                            .flex()
                            .justify_center()
                            .text_size(px(12.))
                            .text_color(rgb(MUTED))
                            .child("Waiting for the code."),
                    )
                    .child(
                        base_button("cancel-pairing-code")
                            .h(px(34.))
                            .w_full()
                            .child("Cancel")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.close_pairing(cx);
                            })),
                    );
            }
        } else if pairing.phase == "paired" {
            body = body
                .child(
                    div()
                        .py(px(12.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .size(px(54.))
                                .rounded(px(27.))
                                .border_1()
                                .border_color(rgb(0x2A7D73))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(24.))
                                .text_color(rgb(ION))
                                .child("✓"),
                        )
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(
                                    pairing
                                        .message
                                        .clone()
                                        .unwrap_or_else(|| "Device paired.".to_owned()),
                                ),
                        )
                        .child(div().text_size(px(10.)).text_color(rgb(MUTED)).child(
                            if is_target {
                                "The device can now connect to this PC."
                            } else {
                                "Arrange the Mac's screen on the canvas, then start edge control."
                            },
                        )),
                )
                .child(
                    primary_button("done-pairing")
                        .h(px(34.))
                        .w_full()
                        .child("Done")
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.close_pairing(cx);
                        })),
                );
        } else {
            body = body
                .child(
                    div()
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .size(px(48.))
                                .rounded(px(24.))
                                .border_1()
                                .border_color(rgb(0x6A3232))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(18.))
                                .text_color(rgb(CORAL))
                                .child("!"),
                        )
                        .child(div().text_size(px(14.)).font_weight(gpui::FontWeight::BOLD).child("Pairing stopped."))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(CORAL))
                                .child(pairing.message.clone().unwrap_or_else(|| "The other device did not complete pairing.".to_owned())),
                        )
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(FAINT))
                                .child("Check that both devices are on the same network and that the code has not expired."),
                        ),
                )
                .child(
                    base_button("retry-pairing")
                        .h(px(34.))
                        .w_full()
                        .child("Try again")
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            engine::cancel_pairing(&this.backend);
                            this.pairing_tab = "target";
                            this.refresh(cx);
                        })),
                );
        }

        panel = panel.child(body);
        div()
            .id("pairing-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x02050AD9))
            .child(panel)
            .into_any_element()
    }

    fn render_activity(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let mut list = div()
            .id("activity-list")
            .flex()
            .flex_col()
            .gap_1()
            .h(px(390.))
            .overflow_y_scroll()
            .p(px(12.))
            .rounded(px(14.))
            .border_1()
            .border_color(rgba(0xFFFFFF14))
            .bg(rgba(0x04060AF2))
            .font_family("Consolas")
            .text_size(px(9.5));
        if self.activity_lines.is_empty() {
            list = list.child(div().text_color(rgb(FAINT)).child("No engine output yet."));
        }
        for line in &self.activity_lines {
            list = list.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .w(px(46.))
                            .flex_none()
                            .text_color(rgb(ION))
                            .child(line.source.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_color(rgb(0xC8D2DE))
                            .child(line.text.clone()),
                    ),
            );
        }
        let panel = div()
            .flex()
            .flex_col()
            .w(px(610.))
            .rounded(px(24.))
            .border_1()
            .border_color(rgba(0xFFFFFF1A))
            .bg(rgba(0x0A0E14FA))
            .shadow(floating_shadow(18., 48., 0x00000080))
            .p(px(24.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .font_family("Georgia")
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_size(px(22.))
                                    .text_color(rgb(TEXT))
                                    .child("Activity"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("meshlinkd output, newest last."),
                            ),
                    )
                    .child(icon_button("close-activity", "×").on_click(cx.listener(
                        |this, _: &gpui::ClickEvent, _w, cx| {
                            this.activity_open = false;
                            cx.notify();
                        },
                    ))),
            )
            .child(div().mt(px(14.)).child(list))
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        quiet_button("open-data-dir")
                            .child("Open data folder")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                if let Err(error) = engine::open_data_dir() {
                                    this.set_notice(error, cx);
                                }
                            })),
                    )
                    .child(base_button("close-activity-foot").child("Close").on_click(
                        cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.activity_open = false;
                            cx.notify();
                        }),
                    )),
            );
        div()
            .id("activity-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x02050AD9))
            .child(panel)
            .into_any_element()
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let viewport_w = f32::from(viewport.width);
        let viewport_h = f32::from(viewport.height);
        let left_visible = !self.left_collapsed;
        let right_visible = !self.right_collapsed;
        let left_w = if left_visible { SIDEBAR_WIDTH } else { 0.0 };
        let right_w = if right_visible { INSPECTOR_WIDTH } else { 0.0 };

        let header_top = OUTER_MARGIN + TITLEBAR_HEIGHT + CARD_GAP;
        let header_left = OUTER_MARGIN + if left_visible { left_w + CARD_GAP } else { 0.0 };
        let header_right = OUTER_MARGIN + if right_visible { right_w + CARD_GAP } else { 0.0 };
        let panel_bottom = OUTER_MARGIN + STATUSBAR_HEIGHT + CARD_GAP;

        // Safe area for the arrangement, inside the floating modules.
        let safe_left = header_left;
        let safe_right = (viewport_w - header_right).max(safe_left + 160.0);
        let safe_top = header_top + CANVAS_HEADER_HEIGHT + 10.0;
        let safe_bottom = (viewport_h - panel_bottom).max(safe_top + 140.0);
        let safe_w = (safe_right - safe_left).max(160.0);
        let safe_h = (safe_bottom - safe_top).max(140.0);
        let canvas_view_w = safe_w;
        let canvas_view_h = safe_h;

        let plates = build_plates(&self.status, &self.layout);
        let bridges = compute_bridges(&plates);
        let (box_min_x, box_min_y, box_max_x, box_max_y) = if plates.is_empty() {
            let bx = world_box(&self.status);
            (bx.min_x, bx.min_y, bx.max_x, bx.max_y)
        } else {
            let min_x = plates.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let min_y = plates.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
            let max_x = plates
                .iter()
                .map(|p| p.x + p.width)
                .fold(f64::NEG_INFINITY, f64::max);
            let max_y = plates
                .iter()
                .map(|p| p.y + p.height)
                .fold(f64::NEG_INFINITY, f64::max);
            (min_x, min_y, max_x, max_y)
        };
        let box_w = (box_max_x - box_min_x).max(1.0);
        let box_h = (box_max_y - box_min_y).max(1.0);
        let fit_pad = 24.0;
        let scale = ((f64::from(canvas_view_w) - fit_pad * 2.0) / box_w)
            .min((f64::from(canvas_view_h) - fit_pad * 2.0) / box_h)
            .min(1.0)
            .max(0.05);
        self.canvas_scale = scale;
        let offset_x =
            f64::from(safe_left) + (f64::from(safe_w) - box_w * scale) / 2.0 - box_min_x * scale;
        let offset_y =
            f64::from(safe_top) + (f64::from(safe_h) - box_h * scale) / 2.0 - box_min_y * scale;

        let selected = self
            .selected_id
            .as_ref()
            .and_then(|id| plates.iter().find(|plate| &plate.id == id))
            .cloned();
        let engine_present = self.status.engine_present;
        let target_live = self.status.target_running;

        let mut root = div()
            .id("meshlink-root")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI");

        // Layer 0: the canvas is the whole window. Starfield, bridges, plates.
        root = root.child(
            img(self.starfield_image.clone())
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w_full()
                .h_full()
                .object_fit(gpui::ObjectFit::Fill),
        );
        root = root.child(self.render_canvas(&plates, &bridges, scale, offset_x, offset_y, cx));

        // Layer 1: floating glass modules over the canvas.

        // Title bar floats near the top edge.
        root = root.child(
            div()
                .absolute()
                .left(px(OUTER_MARGIN))
                .right(px(OUTER_MARGIN))
                .top(px(OUTER_MARGIN))
                .h(px(TITLEBAR_HEIGHT))
                .child(self.render_titlebar(engine_present, target_live, cx)),
        );

        // Arrangement header floats under the title bar, between open panels.
        root = root.child(
            div()
                .absolute()
                .left(px(header_left))
                .right(px(header_right))
                .top(px(header_top))
                .h(px(CANVAS_HEADER_HEIGHT))
                .px(px(4.))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(2.))
                        .child(
                            div()
                                .font_family("Georgia")
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_size(px(23.))
                                .text_color(rgb(TEXT))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child("Arrangement"),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(MUTED))
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .child("Drag a screen against another to bridge edges."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(8.))
                        .when(self.status.mac.is_none(), |this| {
                            this.child(base_button("canvas-pair").child("+  Pair").on_click(
                                cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                    this.open_pairing(cx);
                                }),
                            ))
                        })
                        .child(
                            base_button("auto-arrange")
                                .child("↔  Auto-arrange")
                                .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                    this.arrange(cx);
                                })),
                        ),
                ),
        );

        // Sidebar floats on the left.
        if left_visible {
            root = root.child(
                div()
                    .absolute()
                    .left(px(OUTER_MARGIN))
                    .top(px(header_top))
                    .bottom(px(panel_bottom))
                    .w(px(SIDEBAR_WIDTH))
                    .flex()
                    .child(self.render_sidebar(&plates, engine_present, target_live, cx)),
            );
        } else {
            root = root.child(
                base_button("reopen-left")
                    .absolute()
                    .left(px(OUTER_MARGIN))
                    .bottom(px(panel_bottom))
                    .h(px(27.))
                    .px(px(11.))
                    .rounded(px(14.))
                    .bg(rgba(0x0A0E14F0))
                    .child("◧  Sidebar")
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.toggle_left(cx);
                    })),
            );
        }

        // Inspector floats on the right.
        if right_visible {
            root = root.child(
                div()
                    .absolute()
                    .right(px(OUTER_MARGIN))
                    .top(px(header_top))
                    .bottom(px(panel_bottom))
                    .w(px(INSPECTOR_WIDTH))
                    .flex()
                    .child(self.render_inspector(&plates, &bridges, selected.as_ref(), cx)),
            );
        } else {
            root = root.child(
                base_button("reopen-right")
                    .absolute()
                    .right(px(OUTER_MARGIN))
                    .bottom(px(panel_bottom))
                    .h(px(27.))
                    .px(px(11.))
                    .rounded(px(14.))
                    .bg(rgba(0x0A0E14F0))
                    .child("Inspector  ◨")
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.toggle_right(cx);
                    })),
            );
        }

        // Status bar floats along the bottom edge.
        let mut status_group = div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(dot(if engine_present {
                if target_live { ION } else { FAINT }
            } else {
                CORAL
            }))
            .child(if !engine_present {
                "Engine missing".to_owned()
            } else if target_live {
                "Target live".to_owned()
            } else {
                "Target stopped".to_owned()
            })
            .child(div().text_color(rgba(0xFFFFFF66)).child("·"))
            .child(format!("{} screens", self.status.monitors.len()));
        if self.status.edge_running {
            status_group = status_group
                .child(div().text_color(rgba(0xFFFFFF66)).child("·"))
                .child(format!("Edge live on the {}", self.status.edge_side));
        }
        root = root.child(
            div()
                .absolute()
                .left(px(OUTER_MARGIN))
                .right(px(OUTER_MARGIN))
                .bottom(px(OUTER_MARGIN))
                .h(px(STATUSBAR_HEIGHT))
                .rounded(px(15.))
                .border_1()
                .border_color(rgba(0xFFFFFF14))
                .bg(rgba(0x0A0E14F2))
                .shadow(floating_shadow(4., 14., 0x00000040))
                .px(px(16.))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .text_size(px(9.5))
                .text_color(rgb(FAINT))
                .child(status_group)
                .child(
                    div()
                        .flex_1()
                        .mx(px(16.))
                        .text_size(px(9.5))
                        .text_color(rgb(FAINT))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(self.status.last_line.clone().unwrap_or_default()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            quiet_button("open-activity")
                                .text_size(px(9.5))
                                .child("Activity")
                                .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                    this.activity_open = true;
                                    this.activity_lines = engine::all_activity(&this.backend);
                                    cx.notify();
                                })),
                        )
                        .child(div().text_color(rgba(0xFFFFFF66)).child("·"))
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(9.))
                                .child(format!("v{}", self.status.version)),
                        ),
                ),
        );

        if let Some(notice) = &self.notice {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(panel_bottom + 10.0))
                    .left(px(0.))
                    .right(px(0.))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .px(px(14.))
                            .py(px(9.))
                            .rounded(px(14.))
                            .border_1()
                            .border_color(rgb(0x4A2A2A))
                            .bg(rgba(0x1B1114F2))
                            .shadow(floating_shadow(8., 24., 0x00000059))
                            .text_size(px(11.))
                            .text_color(rgb(0xFFC9C3))
                            .child(notice.clone())
                            .child(
                                icon_button("dismiss-notice", "×").size(px(20.)).on_click(
                                    cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                        this.notice = None;
                                        this.notice_at = None;
                                        cx.notify();
                                    }),
                                ),
                            ),
                    ),
            );
        }

        // Top layer: modal overlays.
        if self.pairing_open {
            root = root.child(self.render_pairing(cx));
        }
        if self.activity_open {
            root = root.child(self.render_activity(cx));
        }
        root
    }
}
