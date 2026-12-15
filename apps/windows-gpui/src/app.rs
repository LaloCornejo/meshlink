//! GPUI application view for the Windows meshlink client.

use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    AnyElement, Context, Entity, Image, ImageFormat, MouseButton, MouseMoveEvent, MouseUpEvent,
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

const BG: u32 = 0x06090F;
const PANEL: u32 = 0x0A0E14;
const PANEL_RAISED: u32 = 0x0F141D;
const PANEL_SOFT: u32 = 0x0C1118;
const HAIRLINE: u32 = 0x1A2230;
const TEXT: u32 = 0xE6EDF3;
const MUTED: u32 = 0x8B98A8;
const FAINT: u32 = 0x5C6878;
const ION: u32 = 0x5FE3CE;
const VIOLET: u32 = 0xB39BFF;
const CORAL: u32 = 0xFF7B72;

const SIDEBAR_WIDTH: f32 = 232.0;
const INSPECTOR_WIDTH: f32 = 274.0;
const TITLEBAR_HEIGHT: f32 = 44.0;
const STATUSBAR_HEIGHT: f32 = 27.0;
const CANVAS_HEADER_HEIGHT: f32 = 78.0;
const CANVAS_PADDING: f32 = 16.0;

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
    } else if value.len() <= 6 {
        value.to_owned()
    } else {
        value[value.len() - 6..].to_owned()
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
    div()
        .size(px(6.))
        .rounded(px(3.))
        .bg(rgb(color))
        .flex_none()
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

fn base_button(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .h(px(28.))
        .px(px(11.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(HAIRLINE))
        .bg(rgb(PANEL_RAISED))
        .text_color(rgb(TEXT))
        .text_size(px(11.))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0x18212D)).border_color(rgb(0x2A3646)))
}

fn primary_button(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap_1()
        .h(px(28.))
        .px(px(11.))
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(0x1F6B63))
        .bg(rgb(0x123B3B))
        .text_color(rgb(0xD9FFF7))
        .text_size(px(11.))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0x184B4A)).border_color(rgb(ION)))
}

fn quiet_button(id: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_1()
        .cursor_pointer()
        .text_size(px(10.5))
        .text_color(rgb(MUTED))
        .hover(|style| style.text_color(rgb(ION)))
}

fn icon_button(id: &'static str, glyph: &'static str) -> Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(26.))
        .rounded(px(7.))
        .text_color(rgb(MUTED))
        .text_size(px(13.))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(0x18212D)).text_color(rgb(TEXT)))
        .child(glyph)
}

fn section_label(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(9.))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(rgb(FAINT))
        .child(text)
}

fn hairline() -> impl IntoElement {
    div().h(px(1.)).w_full().bg(rgb(HAIRLINE))
}

fn info_row(label: &str, value: &str, mono: bool) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .child(div().text_color(rgb(FAINT)).child(label.to_owned()))
        .child(
            div()
                .text_color(rgb(TEXT))
                .when(mono, |this| this.font_family("Consolas"))
                .child(value.to_owned()),
        )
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
            .bg(rgb(PANEL))
            .border_b_1()
            .border_color(rgb(HAIRLINE))
            .child(
                div()
                    .window_control_area(WindowControlArea::Drag)
                    .flex()
                    .items_center()
                    .gap_2()
                    .h_full()
                    .pl(px(14.))
                    .pr(px(12.))
                    .child(img(self.brand_image.clone()).size(px(22.)))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .child("meshlink"),
                    ),
            )
            .child(
                div()
                    .window_control_area(WindowControlArea::Drag)
                    .flex_1()
                    .h_full(),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .pr(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .h(px(24.))
                            .px(px(10.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(rgb(HAIRLINE))
                            .bg(rgb(PANEL_SOFT))
                            .text_size(px(10.5))
                            .child(status_dot(engine_present, target_live))
                            .child(div().text_color(rgb(TEXT)).child(self.status.name.clone()))
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(FAINT))
                                    .child(short_id(&self.status.device_id)),
                            ),
                    )
                    .child(
                        base_button("title-pair")
                            .h(px(24.))
                            .px(px(10.))
                            .rounded(px(12.))
                            .child("+  Pair")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _window, cx| {
                                this.open_pairing(cx);
                            })),
                    )
                    .child(icon_button("win-min", "–").on_click(cx.listener(
                        |_this, _: &gpui::ClickEvent, window, _cx| {
                            window.minimize_window();
                        },
                    )))
                    .child(icon_button("win-max", "□").on_click(cx.listener(
                        |_this, _: &gpui::ClickEvent, window, _cx| {
                            window.zoom_window();
                        },
                    )))
                    .child(icon_button("win-close", "×").on_click(cx.listener(
                        |_this, _: &gpui::ClickEvent, _window, _cx| {
                            hide_main_window();
                        },
                    ))),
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
            .bg(rgb(PANEL_SOFT))
            .px(px(14.))
            .py(px(14.))
            .overflow_hidden();

        sidebar =
            sidebar
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(section_label("THIS PC"))
                        .child(icon_button("collapse-left", "◧").size(px(22.)).on_click(
                            cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.toggle_left(cx);
                            }),
                        )),
                )
                .child(
                    div()
                        .mt(px(1.))
                        .text_size(px(19.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(self.status.name.clone()),
                )
                .child(
                    div()
                        .mt(px(4.))
                        .flex()
                        .items_center()
                        .gap_2()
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
                        .mt(px(5.))
                        .child(
                            quiet_button("toggle-target")
                                .child(if target_live {
                                    "Stop target"
                                } else {
                                    "Start target"
                                })
                                .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                    if this.status.target_running {
                                        this.stop_target();
                                    } else {
                                        this.start_target(cx);
                                    }
                                })),
                        )
                        .child(
                            div()
                                .mt(px(3.))
                                .text_size(px(9.5))
                                .text_color(rgb(FAINT))
                                .child(if self.status.device_id.is_empty() {
                                    "identity appears after the target starts".to_owned()
                                } else {
                                    short_id(&self.status.device_id)
                                }),
                        ),
                )
                .child(div().my(px(12.)).child(hairline()))
                .child(section_label("SCREENS"));

        let mut screen_list = div().flex().flex_col().gap(px(2.)).mt(px(6.));
        for (index, plate) in plates.iter().enumerate() {
            let is_selected = self.selected_id.as_deref() == Some(plate.id.as_str());
            let id = plate.id.clone();
            let meta = if plate.kind == "mac" {
                if plate.online { "online" } else { "paired" }.to_owned()
            } else {
                plate.detail.clone()
            };
            screen_list = screen_list.child(
                div()
                    .id(("screen-row", index))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .h(px(31.))
                    .px(px(8.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(is_selected, |this| this.bg(rgb(0x131C27)))
                    .hover(|style| style.bg(rgb(0x111923)))
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _: &gpui::ClickEvent, _w, cx| {
                            this.selected_id = Some(id.clone());
                            this.forget_armed = false;
                            cx.notify();
                        }
                    }))
                    .child(dot(if plate.kind == "mac" { VIOLET } else { ION }))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.5))
                            .text_color(rgb(TEXT))
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(plate.name.clone()),
                    )
                    .child(div().text_size(px(9.5)).text_color(rgb(FAINT)).child(meta)),
            );
        }
        if plates.is_empty() {
            screen_list = screen_list.child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(FAINT))
                    .child("No displays reported."),
            );
        }
        sidebar = sidebar.child(screen_list);

        sidebar = sidebar.child(
            div()
                .mt(px(14.))
                .flex()
                .flex_col()
                .child(section_label("PAIRED")),
        );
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
        let mut paired_list = div().flex().flex_col().gap(px(2.)).mt(px(6.));
        if let Some(mac) = &self.status.mac {
            if !plates.iter().any(|plate| plate.kind == "mac") {
                paired_list = paired_list.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .h(px(30.))
                        .px(px(8.))
                        .child(dot(VIOLET))
                        .child(div().flex_1().text_size(px(11.5)).child(mac.name.clone()))
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(rgb(FAINT))
                                .child(if mac.online { "online" } else { "paired" }),
                        ),
                );
            }
        }
        for peer in &paired_peers {
            paired_list = paired_list.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(px(30.))
                    .px(px(8.))
                    .child(dot(VIOLET))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.5))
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
        if self.status.mac.is_none() && paired_peers.is_empty() {
            paired_list = paired_list.child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(FAINT))
                    .child("No paired devices."),
            );
        }
        sidebar = sidebar.child(paired_list).child(
            div().mt(px(8.)).child(
                quiet_button("sidebar-pair")
                    .child("+  Pair a device")
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.open_pairing(cx);
                    })),
            ),
        );

        if self
            .status
            .mac
            .as_ref()
            .is_some_and(|mac| mac.kind == "target")
        {
            sidebar = sidebar
                .child(div().my(px(12.)).child(hairline()))
                .child(section_label("EDGE CONTROL"))
                .child(
                    div()
                        .mt(px(6.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(11.))
                        .text_color(rgb(MUTED))
                        .child(dot(if self.status.edge_running { ION } else { FAINT }))
                        .child(if self.status.edge_running {
                            "Edge live"
                        } else {
                            "Waiting for Mac…"
                        }),
                );
        }

        sidebar = sidebar
            .child(div().my(px(12.)).child(hairline()))
            .child(section_label("STARTUP"))
            .child(
                div()
                    .id("startup-toggle")
                    .mt(px(6.))
                    .flex()
                    .items_center()
                    .gap_2()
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
                    .child(
                        div()
                            .size(px(14.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if self.status.launch_at_login {
                                rgb(ION)
                            } else {
                                rgb(0x374352)
                            })
                            .bg(if self.status.launch_at_login {
                                rgb(0x1C5B55)
                            } else {
                                rgb(PANEL)
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(9.))
                            .text_color(rgb(TEXT))
                            .when(self.status.launch_at_login, |this| this.child("✓")),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(MUTED))
                            .child("Launch at login"),
                    ),
            )
            .child(div().flex_1())
            .child(section_label("ENGINE"))
            .child(
                div()
                    .mt(px(4.))
                    .text_size(px(10.5))
                    .text_color(rgb(if engine_present { MUTED } else { CORAL }))
                    .child(if engine_present {
                        "meshlinkd ready"
                    } else {
                        "meshlinkd missing"
                    }),
            )
            .child(
                div()
                    .text_size(px(9.5))
                    .text_color(rgb(FAINT))
                    .child(format!("Windows shell · GPUI · v{}", self.status.version)),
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
            .bg(rgb(PANEL_SOFT))
            .px(px(16.))
            .py(px(14.))
            .overflow_hidden();

        inspector = inspector.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(section_label("SCREEN"))
                .child(
                    icon_button("collapse-right", "◨")
                        .size(px(22.))
                        .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                            this.toggle_right(cx);
                        })),
                ),
        );

        let Some(selected) = selected else {
            return inspector.child(
                div()
                    .mt(px(6.))
                    .text_size(px(11.))
                    .text_color(rgb(MUTED))
                    .child("Select a screen."),
            );
        };

        let monitor = if selected.kind == "monitor" {
            self.status
                .monitors
                .iter()
                .find(|monitor| layout::monitor_plate_id(&monitor.id) == selected.id)
        } else {
            None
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
                    .mt(px(2.))
                    .text_size(px(20.))
                    .font_weight(gpui::FontWeight::BOLD)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(selected.name.clone()),
            )
            .child(
                div()
                    .mt(px(3.))
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_size(px(9.5))
                    .text_color(rgb(MUTED))
                    .child(platform_label(&selected.platform).to_uppercase())
                    .child("·")
                    .child(selected.detail.clone()),
            )
            .child(div().my(px(12.)).child(hairline()));

        if let Some(monitor) = monitor {
            inspector = inspector.child(section_label("PANEL")).child(
                div()
                    .mt(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .text_size(px(10.5))
                    .child(info_row("Resolution", &selected.detail, true))
                    .child(info_row(
                        "Position",
                        &format!("{}, {}", monitor.x, monitor.y),
                        true,
                    ))
                    .child(info_row(
                        "Scale",
                        &format!("{}%", (monitor.scale * 100.0).round()),
                        true,
                    ))
                    .child(info_row(
                        "Role",
                        if monitor.primary {
                            "Primary"
                        } else {
                            "Extended"
                        },
                        false,
                    )),
            );
        }

        if is_mac {
            if let Some(mac) = &self.status.mac {
                inspector = inspector.child(section_label("ROLE")).child(
                    div()
                        .mt(px(6.))
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .text_size(px(10.5))
                        .child(info_row(
                            "Mode",
                            if mac.kind == "target" {
                                "This PC controls the Mac"
                            } else {
                                "The Mac controls this PC"
                            },
                            false,
                        ))
                        .when_some(mac.address.clone(), |this, address| {
                            this.child(info_row("Target", &address, true))
                        })
                        .child(info_row(
                            "State",
                            if selected.online { "online" } else { "paired" },
                            false,
                        )),
                );
            }
        }

        inspector = inspector.child(div().my(px(12.)).child(hairline()));
        inspector = inspector.child(section_label("BRIDGE"));
        let selected_bridges: Vec<&Bridge> = bridges
            .iter()
            .filter(|bridge| bridge.a_id == selected.id || bridge.b_id == selected.id)
            .collect();
        if selected_bridges.is_empty() {
            inspector = inspector.child(
                div()
                    .mt(px(6.))
                    .text_size(px(10.5))
                    .text_color(rgb(MUTED))
                    .child(if is_mac {
                        "No bridge. Dock the Mac against a PC screen edge."
                    } else {
                        "No bridge. Drag this screen against the Mac."
                    }),
            );
        } else {
            let mut bridge_box = div()
                .mt(px(6.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .text_size(px(10.5));
            for bridge in selected_bridges {
                let neighbor_id = if bridge.a_id == selected.id {
                    &bridge.b_id
                } else {
                    &bridge.a_id
                };
                if let Some(neighbor) = plates.iter().find(|plate| &plate.id == neighbor_id) {
                    let edge = if bridge.vertical {
                        if selected.x < neighbor.x {
                            "Right edge"
                        } else {
                            "Left edge"
                        }
                    } else if selected.y < neighbor.y {
                        "Bottom edge"
                    } else {
                        "Top edge"
                    };
                    bridge_box = bridge_box.child(info_row(edge, &neighbor.name, false));
                }
            }
            inspector = inspector.child(bridge_box);
        }

        if mac_target {
            inspector = inspector
                .child(div().my(px(12.)).child(hairline()))
                .child(section_label("EDGE CONTROL"))
                .child(
                    div()
                        .mt(px(6.))
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(px(10.5))
                        .text_color(rgb(MUTED))
                        .child(dot(if self.status.edge_running { ION } else { FAINT }))
                        .child(if self.status.edge_running {
                            format!("Edge live on the {} edge", self.status.edge_side)
                        } else {
                            "Waiting for the Mac…".to_owned()
                        }),
                )
                .child(div().my(px(12.)).child(hairline()))
                .child(section_label("FILES"))
                .child(
                    div()
                        .mt(px(6.))
                        .w_full()
                        .h(px(32.))
                        .px(px(9.))
                        .flex()
                        .items_center()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(HAIRLINE))
                        .bg(rgb(PANEL))
                        .text_color(rgb(TEXT))
                        .child(self.file_input.clone()),
                )
                .child(
                    div().mt(px(7.)).child(
                        base_button("send-file")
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
                        .mt(px(6.))
                        .text_size(px(9.5))
                        .text_color(rgb(FAINT))
                        .child("The Mac writes received files to Downloads/meshlink."),
                );
        }

        if is_mac {
            if let Some(mac) = &self.status.mac {
                let device_id = mac.device_id.clone();
                inspector = inspector
                    .child(div().flex_1())
                    .child(hairline())
                    .child(section_label("IDENTITY"))
                    .child(
                        div()
                            .mt(px(5.))
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child(group_id(
                                &mac.device_id.chars().take(16).collect::<String>(),
                            )),
                    )
                    .child(
                        div().mt(px(7.)).child(
                            quiet_button("forget-mac")
                                .when(self.forget_armed, |this| this.text_color(rgb(CORAL)))
                                .child(if self.forget_armed {
                                    "Confirm removal"
                                } else {
                                    "Forget this Mac"
                                })
                                .on_click(cx.listener(
                                    move |this, _: &gpui::ClickEvent, _w, cx| {
                                        if this.forget_armed {
                                            this.unpair(&device_id, cx);
                                        } else {
                                            this.forget_armed = true;
                                            cx.notify();
                                        }
                                    },
                                )),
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
            .relative()
            .flex_1()
            .min_h(px(120.))
            .w_full()
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(0x121A25))
            .bg(linear_gradient(
                145.,
                linear_color_stop(rgb(0x0C121B), 0.),
                linear_color_stop(rgb(0x111524), 1.),
            ))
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

        for bridge in bridges {
            let (sx, sy) = to_screen(bridge.start_x, bridge.start_y);
            let (ex, ey) = to_screen(bridge.end_x, bridge.end_y);
            if bridge.vertical {
                let top = sy.min(ey);
                let height = (sy - ey).abs().max(2.0);
                canvas_view = canvas_view.child(
                    div()
                        .absolute()
                        .left(px(sx - 1.0))
                        .top(px(top))
                        .w(px(2.))
                        .h(px(height))
                        .bg(linear_gradient(
                            180.,
                            linear_color_stop(rgb(0x1E6A63), 0.0),
                            linear_color_stop(rgb(ION), 1.0),
                        )),
                );
            } else {
                let left = sx.min(ex);
                let width = (sx - ex).abs().max(2.0);
                canvas_view = canvas_view.child(
                    div()
                        .absolute()
                        .left(px(left))
                        .top(px(sy - 1.0))
                        .w(px(width))
                        .h(px(2.))
                        .bg(linear_gradient(
                            90.,
                            linear_color_stop(rgb(0x1E6A63), 0.0),
                            linear_color_stop(rgb(ION), 1.0),
                        )),
                );
            }
        }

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
            let mut plate_el = div()
                .id(("plate", index))
                .absolute()
                .left(px(px_x))
                .top(px(px_y))
                .w(px(plate_w.max(48.0)))
                .h(px(plate_h.max(36.0)))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(if is_selected {
                    ION
                } else if is_mac {
                    0x35405A
                } else {
                    0x202B38
                }))
                .bg(linear_gradient(
                    145.,
                    linear_color_stop(rgb(if is_mac { 0x151825 } else { 0x131C27 }), 0.),
                    linear_color_stop(rgb(if is_mac { 0x0B1020 } else { 0x0B1119 }), 1.),
                ))
                .cursor_move()
                .overflow_hidden()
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
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .px(px(9.))
                    .pt(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .bg(rgb(if is_mac { 0x2A214D } else { 0x123B3B }))
                                    .text_size(px(8.))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(rgb(if is_mac { VIOLET } else { ION }))
                                    .child(if is_mac { "MAC" } else { "WIN" }),
                            )
                            .when(is_selected, |this| {
                                this.child(div().text_size(px(8.)).text_color(rgb(ION)).child("●"))
                            }),
                    )
                    .child(dot(if plate.online { ION } else { FAINT })),
            );

            if plate_h > 92.0 {
                plate_el = plate_el
                    .child(
                        div()
                            .px(px(10.))
                            .mt(px(12.))
                            .text_size(px(15.))
                            .font_weight(gpui::FontWeight::BOLD)
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .child(plate.name.clone()),
                    )
                    .child(
                        div()
                            .px(px(10.))
                            .mt(px(3.))
                            .text_size(px(9.5))
                            .text_color(rgb(MUTED))
                            .child(if is_mac {
                                plate
                                    .address
                                    .clone()
                                    .unwrap_or_else(|| plate.detail.clone())
                            } else {
                                plate.detail.clone()
                            }),
                    );
            } else if plate_h > 48.0 {
                plate_el = plate_el.child(
                    div()
                        .px(px(9.))
                        .mt(px(6.))
                        .text_size(px(10.))
                        .text_color(rgb(MUTED))
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(plate.name.clone()),
                );
            }
            if is_selected {
                plate_el = plate_el.child(
                    div()
                        .absolute()
                        .bottom(px(6.))
                        .right(px(8.))
                        .text_size(px(8.5))
                        .text_color(rgb(ION))
                        .child("selected"),
                );
            }
            canvas_view = canvas_view.child(plate_el);
        }

        if plates.is_empty() {
            canvas_view = canvas_view.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(rgb(MUTED))
                            .child("No screens to arrange yet."),
                    )
                    .child(
                        primary_button("empty-pair")
                            .child("+  Pair a device")
                            .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.open_pairing(cx);
                            })),
                    ),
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
            .w(px(408.))
            .max_h(px(700.))
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(0x263142))
            .bg(rgb(PANEL))
            .p(px(22.))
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
                                    .text_size(px(20.))
                                    .font_weight(gpui::FontWeight::BOLD)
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
            .rounded(px(9.))
            .border_1()
            .border_color(rgb(HAIRLINE))
            .bg(rgb(0x070A10))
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
            .rounded(px(16.))
            .border_1()
            .border_color(rgb(0x263142))
            .bg(rgb(PANEL))
            .p(px(22.))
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
                                    .text_size(px(20.))
                                    .font_weight(gpui::FontWeight::BOLD)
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
        let left_w = if self.left_collapsed {
            0.0
        } else {
            SIDEBAR_WIDTH
        };
        let right_w = if self.right_collapsed {
            0.0
        } else {
            INSPECTOR_WIDTH
        };
        let left_divider = if self.left_collapsed { 0.0 } else { 1.0 };
        let right_divider = if self.right_collapsed { 0.0 } else { 1.0 };
        let canvas_area_w =
            (viewport_w - left_w - right_w - left_divider - right_divider).max(200.0);
        let canvas_view_w = (canvas_area_w - CANVAS_PADDING * 2.0).max(120.0);
        let canvas_view_h = (viewport_h
            - TITLEBAR_HEIGHT
            - STATUSBAR_HEIGHT
            - CANVAS_HEADER_HEIGHT
            - CANVAS_PADDING * 2.0)
            .max(140.0);

        let plates = build_plates(&self.status, &self.layout);
        let bridges = compute_bridges(&plates);
        let box_rect = world_box(&self.status);
        let box_w = (box_rect.max_x - box_rect.min_x).max(1.0);
        let box_h = (box_rect.max_y - box_rect.min_y).max(1.0);
        let scale = ((f64::from(canvas_view_w) - 56.0) / box_w)
            .min((f64::from(canvas_view_h) - 56.0) / box_h)
            .min(1.0)
            .max(0.05);
        self.canvas_scale = scale;
        let offset_x = (f64::from(canvas_view_w) - box_w * scale) / 2.0 - box_rect.min_x * scale;
        let offset_y = (f64::from(canvas_view_h) - box_h * scale) / 2.0 - box_rect.min_y * scale;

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

        root = root.child(self.render_titlebar(engine_present, target_live, cx));

        let mut body = div().flex().flex_row().flex_1().min_h(px(0.));

        if !self.left_collapsed {
            body = body
                .child(self.render_sidebar(&plates, engine_present, target_live, cx))
                .child(div().w(px(1.)).h_full().flex_none().bg(rgb(HAIRLINE)));
        }

        let mut canvas_area = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .px(px(CANVAS_PADDING))
            .pb(px(CANVAS_PADDING));

        canvas_area = canvas_area.child(
            div()
                .flex()
                .flex_row()
                .items_start()
                .justify_between()
                .h(px(CANVAS_HEADER_HEIGHT))
                .pt(px(18.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_size(px(25.))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child("Arrangement"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(MUTED))
                                .child("Drag a screen against another to bridge their edges."),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .mt(px(6.))
                        .when(self.status.mac.is_none(), |this| {
                            this.child(base_button("canvas-pair").child("+  Pair").on_click(
                                cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                    this.open_pairing(cx);
                                }),
                            ))
                        })
                        .child(
                            base_button("auto-arrange")
                                .child("⇄  Auto-arrange")
                                .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                    this.arrange(cx);
                                })),
                        ),
                ),
        );

        canvas_area =
            canvas_area.child(self.render_canvas(&plates, &bridges, scale, offset_x, offset_y, cx));

        if self.left_collapsed {
            canvas_area = canvas_area.child(
                base_button("reopen-left")
                    .absolute()
                    .left(px(14.))
                    .bottom(px(14.))
                    .h(px(26.))
                    .px(px(9.))
                    .child("◧  Sidebar")
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.toggle_left(cx);
                    })),
            );
        }
        if self.right_collapsed {
            canvas_area = canvas_area.child(
                base_button("reopen-right")
                    .absolute()
                    .right(px(14.))
                    .bottom(px(14.))
                    .h(px(26.))
                    .px(px(9.))
                    .child("Inspector  ◨")
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                        this.toggle_right(cx);
                    })),
            );
        }

        body = body.child(canvas_area);
        if !self.right_collapsed {
            body = body
                .child(div().w(px(1.)).h_full().flex_none().bg(rgb(HAIRLINE)))
                .child(self.render_inspector(&plates, &bridges, selected.as_ref(), cx));
        }
        root = root.child(body);

        let mut status_group = div()
            .flex()
            .items_center()
            .gap_2()
            .child(status_dot(engine_present, target_live))
            .child(if !engine_present {
                "meshlinkd missing"
            } else if target_live {
                "Target live"
            } else {
                "Target stopped"
            })
            .child(div().text_color(rgb(FAINT)).child("·"))
            .child(format!("{} screens", self.status.monitors.len()));
        if self.status.edge_running {
            status_group = status_group
                .child(div().text_color(rgb(FAINT)).child("·"))
                .child(format!("Edge live on the {}", self.status.edge_side));
        }
        root = root.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .h(px(STATUSBAR_HEIGHT))
                .w_full()
                .px(px(14.))
                .bg(rgb(PANEL))
                .border_t_1()
                .border_color(rgb(HAIRLINE))
                .text_size(px(10.))
                .text_color(rgb(MUTED))
                .child(status_group)
                .child(
                    div()
                        .flex_1()
                        .mx(px(14.))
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
                        .gap_2()
                        .child(quiet_button("open-activity").child("Activity").on_click(
                            cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                this.activity_open = true;
                                this.activity_lines = engine::all_activity(&this.backend);
                                cx.notify();
                            }),
                        ))
                        .child(div().text_color(rgb(FAINT)).child("·"))
                        .child(format!("v{}", self.status.version)),
                ),
        );

        if let Some(notice) = &self.notice {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(40.))
                    .left(px(0.))
                    .right(px(0.))
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px(px(14.))
                            .py(px(9.))
                            .rounded(px(10.))
                            .border_1()
                            .border_color(rgb(0x4A2A2A))
                            .bg(rgb(0x1B1114))
                            .text_size(px(11.))
                            .text_color(rgb(0xFFC9C3))
                            .child(notice.clone())
                            .child(icon_button("dismiss-notice", "×").size(px(20.)).on_click(
                                cx.listener(|this, _: &gpui::ClickEvent, _w, cx| {
                                    this.notice = None;
                                    this.notice_at = None;
                                    cx.notify();
                                }),
                            )),
                    ),
            );
        }

        if self.pairing_open {
            root = root.child(self.render_pairing(cx));
        }
        if self.activity_open {
            root = root.child(self.render_activity(cx));
        }
        root
    }
}
