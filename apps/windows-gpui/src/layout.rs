//! Screen arrangement geometry, ported from the Tauri frontend.

use std::collections::{HashMap, HashSet};

use crate::state::{LayoutSettings, MonitorView, Point, Status};

pub const SCALE: f64 = 0.16;
pub const MAC_SCREEN_WIDTH: u32 = 1512;
pub const MAC_SCREEN_HEIGHT: u32 = 982;
pub const MAC_WIDTH: f64 = MAC_SCREEN_WIDTH as f64 * SCALE;
pub const MAC_HEIGHT: f64 = MAC_SCREEN_HEIGHT as f64 * SCALE;
const GUTTER_X: f64 = 130.0;
const GUTTER_Y: f64 = 120.0;
const MIN_OVERLAP: f64 = 32.0;

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub fn monitor_plate_id(id: &str) -> String {
    format!("screen:{id}")
}

pub fn mac_plate_id(device_id: &str) -> String {
    format!("mac:{device_id}")
}

#[derive(Clone, Debug)]
pub struct Plate {
    pub id: String,
    pub kind: &'static str,
    pub name: String,
    pub platform: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub online: bool,
    pub primary: bool,
    pub scale: Option<f64>,
    pub address: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct Bridge {
    pub id: String,
    pub a_id: String,
    pub b_id: String,
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
    pub mid_x: f64,
    pub mid_y: f64,
    pub vertical: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Guide {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct BoxRect {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

#[derive(Clone, Debug)]
pub struct EdgePlacement {
    pub side: &'static str,
    pub between: bool,
    pub boundary_x: Option<i32>,
}

pub fn auto_layout(status: &Status, mac_width: u32) -> HashMap<String, Point> {
    let mut positions = HashMap::new();
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for monitor in &status.monitors {
        let x = f64::from(monitor.x) * SCALE;
        let y = f64::from(monitor.y) * SCALE;
        let width = f64::from(monitor.width) * SCALE;
        let height = f64::from(monitor.height) * SCALE;
        positions.insert(
            monitor_plate_id(&monitor.id),
            Point {
                x: round2(x),
                y: round2(y),
            },
        );
        min_x = min_x.min(x);
        max_x = max_x.max(x + width);
        max_y = max_y.max(y + height);
    }

    if let Some(mac) = &status.mac {
        let x = if min_x.is_finite() && max_x.is_finite() {
            (min_x + max_x) / 2.0 - f64::from(mac_width) * SCALE / 2.0
        } else {
            0.0
        };
        positions.insert(
            mac_plate_id(&mac.device_id),
            Point {
                x: round2(x),
                y: round2(if max_y.is_finite() { max_y } else { 0.0 }),
            },
        );
    }
    positions
}

pub fn build_plates(status: &Status, layout: &LayoutSettings) -> Vec<Plate> {
    let automatic = auto_layout(status, layout.mac_width);
    let mut monitors: Vec<&MonitorView> = status.monitors.iter().collect();
    monitors.sort_by(|left, right| left.x.cmp(&right.x).then(left.y.cmp(&right.y)));

    let mut plates: Vec<Plate> = monitors
        .into_iter()
        .map(|monitor| {
            let id = monitor_plate_id(&monitor.id);
            let point = layout
                .positions
                .get(&id)
                .or_else(|| automatic.get(&id))
                .cloned()
                .unwrap_or(Point { x: 0.0, y: 0.0 });
            Plate {
                id,
                kind: "monitor",
                name: monitor.name.clone(),
                platform: "windows".to_owned(),
                x: point.x,
                y: point.y,
                width: f64::from(monitor.width) * SCALE,
                height: f64::from(monitor.height) * SCALE,
                online: true,
                primary: monitor.primary,
                scale: Some(monitor.scale),
                address: None,
                detail: format!("{} × {}", monitor.width, monitor.height),
            }
        })
        .collect();

    if let Some(mac) = &status.mac {
        let id = mac_plate_id(&mac.device_id);
        let point = layout
            .positions
            .get(&id)
            .or_else(|| automatic.get(&id))
            .cloned()
            .unwrap_or(Point { x: 0.0, y: 0.0 });
        plates.push(Plate {
            id,
            kind: "mac",
            name: mac.name.clone(),
            platform: "mac".to_owned(),
            x: point.x,
            y: point.y,
            width: f64::from(if layout.mac_width == 0 {
                MAC_SCREEN_WIDTH
            } else {
                layout.mac_width
            }) * SCALE,
            height: f64::from(if layout.mac_height == 0 {
                MAC_SCREEN_HEIGHT
            } else {
                layout.mac_height
            }) * SCALE,
            online: mac.online,
            primary: false,
            scale: None,
            address: mac.address.clone(),
            detail: "Paired".to_owned(),
        });
    }
    plates
}

pub fn reconcile_layout(
    previous: &LayoutSettings,
    status: &Status,
    reset: bool,
) -> Option<LayoutSettings> {
    let automatic = auto_layout(status, previous.mac_width);
    let ids: HashSet<String> = automatic.keys().cloned().collect();
    let mut positions = if reset {
        automatic.clone()
    } else {
        previous.positions.clone()
    };
    let mut changed = reset;

    for (id, point) in &automatic {
        if !positions.contains_key(id) {
            positions.insert(id.clone(), point.clone());
            changed = true;
        }
    }
    let before = positions.len();
    positions.retain(|id, _| ids.contains(id));
    if positions.len() != before {
        changed = true;
    }

    if !changed {
        return None;
    }
    let mut next = previous.clone();
    next.positions = positions;
    Some(next)
}

pub fn compute_edge(plates: &[Plate], monitors: &[MonitorView]) -> EdgePlacement {
    let Some(mac) = plates.iter().find(|plate| plate.kind == "mac") else {
        return EdgePlacement {
            side: "right",
            between: false,
            boundary_x: None,
        };
    };
    let mut monitor_plates: Vec<&Plate> = plates
        .iter()
        .filter(|plate| plate.kind == "monitor")
        .collect();
    monitor_plates.sort_by(|left, right| left.x.total_cmp(&right.x));
    if monitor_plates.is_empty() {
        return EdgePlacement {
            side: "right",
            between: false,
            boundary_x: None,
        };
    }
    let min_x = monitor_plates
        .iter()
        .map(|plate| plate.x)
        .fold(f64::INFINITY, f64::min);
    let max_x = monitor_plates
        .iter()
        .map(|plate| plate.x + plate.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let min_y = monitor_plates
        .iter()
        .map(|plate| plate.y)
        .fold(f64::INFINITY, f64::min);
    let max_y = monitor_plates
        .iter()
        .map(|plate| plate.y + plate.height)
        .fold(f64::NEG_INFINITY, f64::max);
    let center = mac.x + mac.width / 2.0;
    let center_y = mac.y + mac.height / 2.0;

    if center <= min_x {
        return EdgePlacement {
            side: "left",
            between: false,
            boundary_x: None,
        };
    }
    if center >= max_x {
        return EdgePlacement {
            side: "right",
            between: false,
            boundary_x: None,
        };
    }
    if center_y <= min_y {
        return EdgePlacement {
            side: "top",
            between: false,
            boundary_x: None,
        };
    }
    if center_y >= max_y {
        return EdgePlacement {
            side: "bottom",
            between: false,
            boundary_x: None,
        };
    }

    let mut boundary_x = None;
    for index in 0..monitor_plates.len().saturating_sub(1) {
        let left = monitor_plates[index];
        let right = monitor_plates[index + 1];
        if center >= left.x && center <= right.x + right.width {
            if let Some(real) = monitors
                .iter()
                .find(|monitor| monitor_plate_id(&monitor.id) == left.id)
            {
                boundary_x = Some(real.x + real.width as i32);
            }
            break;
        }
    }
    EdgePlacement {
        side: if center < (min_x + max_x) / 2.0 {
            "left"
        } else {
            "right"
        },
        between: true,
        boundary_x,
    }
}

pub fn world_box(status: &Status) -> BoxRect {
    let automatic = auto_layout(status, MAC_SCREEN_WIDTH);
    let mut points: Vec<(f64, f64, f64, f64)> = Vec::new();
    for monitor in &status.monitors {
        if let Some(point) = automatic.get(&monitor_plate_id(&monitor.id)) {
            points.push((
                point.x,
                point.y,
                f64::from(monitor.width) * SCALE,
                f64::from(monitor.height) * SCALE,
            ));
        }
    }
    if let Some(mac) = &status.mac {
        if let Some(point) = automatic.get(&mac_plate_id(&mac.device_id)) {
            points.push((point.x, point.y, MAC_WIDTH, MAC_HEIGHT));
        }
    }
    if points.is_empty() {
        return BoxRect {
            min_x: -600.0,
            min_y: -400.0,
            max_x: 600.0,
            max_y: 400.0,
        };
    }
    let min_x = points.iter().map(|p| p.0).fold(f64::INFINITY, f64::min) - GUTTER_X;
    let min_y = points.iter().map(|p| p.1).fold(f64::INFINITY, f64::min) - GUTTER_Y;
    let max_x = points
        .iter()
        .map(|p| p.0 + p.2)
        .fold(f64::NEG_INFINITY, f64::max)
        + GUTTER_X;
    let max_y = points
        .iter()
        .map(|p| p.1 + p.3)
        .fold(f64::NEG_INFINITY, f64::max)
        + GUTTER_Y;
    BoxRect {
        min_x,
        min_y,
        max_x,
        max_y,
    }
}

pub fn snap_plate(
    plate: &Plate,
    others: &[Plate],
    tolerance: f64,
    min_overlap: f64,
) -> Option<(f64, f64, Guide)> {
    let mut best: Option<(f64, f64, f64, Guide)> = None;
    let mut consider = |distance: f64, x: f64, y: f64, guide: Guide| {
        if best.as_ref().is_none_or(|current| distance < current.0) {
            best = Some((distance, x, y, guide));
        }
    };

    for other in others {
        if other.id == plate.id {
            continue;
        }
        let other_right = other.x + other.width;
        let other_bottom = other.y + other.height;

        if (plate.x - other_right).abs() <= tolerance {
            let overlap = other_bottom.min(plate.y + plate.height) - other.y.max(plate.y);
            if overlap >= min_overlap {
                consider(
                    (plate.x - other_right).abs(),
                    other_right,
                    plate.y,
                    Guide {
                        x: other_right - 1.0,
                        y: other.y.max(plate.y),
                        width: 2.0,
                        height: overlap,
                    },
                );
            }
        }

        let left_x = other.x - plate.width;
        if (plate.x - left_x).abs() <= tolerance {
            let overlap = other_bottom.min(plate.y + plate.height) - other.y.max(plate.y);
            if overlap >= min_overlap {
                consider(
                    (plate.x - left_x).abs(),
                    left_x,
                    plate.y,
                    Guide {
                        x: other.x - 1.0,
                        y: other.y.max(plate.y),
                        width: 2.0,
                        height: overlap,
                    },
                );
            }
        }

        if (plate.y - other_bottom).abs() <= tolerance {
            let overlap = other_right.min(plate.x + plate.width) - other.x.max(plate.x);
            if overlap >= min_overlap {
                consider(
                    (plate.y - other_bottom).abs(),
                    plate.x,
                    other_bottom,
                    Guide {
                        x: other.x.max(plate.x),
                        y: other_bottom - 1.0,
                        width: overlap,
                        height: 2.0,
                    },
                );
            }
        }

        let top_y = other.y - plate.height;
        if (plate.y - top_y).abs() <= tolerance {
            let overlap = other_right.min(plate.x + plate.width) - other.x.max(plate.x);
            if overlap >= min_overlap {
                consider(
                    (plate.y - top_y).abs(),
                    plate.x,
                    top_y,
                    Guide {
                        x: other.x.max(plate.x),
                        y: other.y - 1.0,
                        width: overlap,
                        height: 2.0,
                    },
                );
            }
        }
    }
    best.map(|(_, x, y, guide)| (x, y, guide))
}

pub fn compute_bridges(plates: &[Plate]) -> Vec<Bridge> {
    let Some(mac) = plates.iter().find(|plate| plate.kind == "mac") else {
        return Vec::new();
    };
    let mut bridges = Vec::new();
    for monitor in plates.iter().filter(|plate| plate.kind == "monitor") {
        let vertical_overlap =
            (mac.y + mac.height).min(monitor.y + monitor.height) - mac.y.max(monitor.y);
        let horizontal_overlap =
            (mac.x + mac.width).min(monitor.x + monitor.width) - mac.x.max(monitor.x);
        let mut candidates: Vec<(f64, Bridge)> = Vec::new();

        if vertical_overlap >= MIN_OVERLAP && (mac.x - (monitor.x + monitor.width)).abs() <= 3.0 {
            let start = mac.y.max(monitor.y);
            let end = (mac.y + mac.height).min(monitor.y + monitor.height);
            candidates.push((
                vertical_overlap,
                Bridge {
                    id: format!("{}-{}-right", monitor.id, mac.id),
                    a_id: monitor.id.clone(),
                    b_id: mac.id.clone(),
                    start_x: mac.x,
                    start_y: start,
                    end_x: mac.x,
                    end_y: end,
                    mid_x: mac.x,
                    mid_y: (start + end) / 2.0,
                    vertical: true,
                },
            ));
        }
        if vertical_overlap >= MIN_OVERLAP && (monitor.x - (mac.x + mac.width)).abs() <= 3.0 {
            let start = mac.y.max(monitor.y);
            let end = (mac.y + mac.height).min(monitor.y + monitor.height);
            candidates.push((
                vertical_overlap,
                Bridge {
                    id: format!("{}-{}-left", monitor.id, mac.id),
                    a_id: monitor.id.clone(),
                    b_id: mac.id.clone(),
                    start_x: monitor.x,
                    start_y: start,
                    end_x: monitor.x,
                    end_y: end,
                    mid_x: monitor.x,
                    mid_y: (start + end) / 2.0,
                    vertical: true,
                },
            ));
        }
        if horizontal_overlap >= MIN_OVERLAP && (mac.y - (monitor.y + monitor.height)).abs() <= 3.0
        {
            let start = mac.x.max(monitor.x);
            let end = (mac.x + mac.width).min(monitor.x + monitor.width);
            candidates.push((
                horizontal_overlap,
                Bridge {
                    id: format!("{}-{}-bottom", monitor.id, mac.id),
                    a_id: monitor.id.clone(),
                    b_id: mac.id.clone(),
                    start_x: start,
                    start_y: mac.y,
                    end_x: end,
                    end_y: mac.y,
                    mid_x: (start + end) / 2.0,
                    mid_y: mac.y,
                    vertical: false,
                },
            ));
        }
        if horizontal_overlap >= MIN_OVERLAP && (monitor.y - (mac.y + mac.height)).abs() <= 3.0 {
            let start = mac.x.max(monitor.x);
            let end = (mac.x + mac.width).min(monitor.x + monitor.width);
            candidates.push((
                horizontal_overlap,
                Bridge {
                    id: format!("{}-{}-top", monitor.id, mac.id),
                    a_id: monitor.id.clone(),
                    b_id: mac.id.clone(),
                    start_x: start,
                    start_y: monitor.y,
                    end_x: end,
                    end_y: monitor.y,
                    mid_x: (start + end) / 2.0,
                    mid_y: monitor.y,
                    vertical: false,
                },
            ));
        }
        candidates.sort_by(|left, right| right.0.total_cmp(&left.0));
        if let Some((_, bridge)) = candidates.into_iter().next() {
            bridges.push(bridge);
        }
    }
    bridges
}
