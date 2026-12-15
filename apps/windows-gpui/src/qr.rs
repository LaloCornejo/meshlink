//! Styled pairing QR renderer matching the Mac SwiftUI design.

use qrcode::{Color as QrColor, EcLevel, QrCode};

const FINAL: usize = 472;
const SS: usize = 2;
const SIZE: usize = FINAL * SS;

#[derive(Clone, Copy)]
enum Paint {
    Ink,
    Face,
    Solid([f32; 3]),
}

struct Canvas {
    buf: Vec<u8>,
}

impl Canvas {
    fn new() -> Self {
        Self {
            buf: vec![0; SIZE * SIZE * 4],
        }
    }

    fn color(paint: Paint, x: f32, y: f32) -> [f32; 3] {
        let t = ((x + y) / (2.0 * SIZE as f32)).clamp(0.0, 1.0);
        match paint {
            Paint::Face => {
                let a = [0.965, 0.992, 0.986];
                let b = [0.925, 0.950, 1.0];
                [
                    a[0] + (b[0] - a[0]) * t,
                    a[1] + (b[1] - a[1]) * t,
                    a[2] + (b[2] - a[2]) * t,
                ]
            }
            Paint::Ink => {
                let a = [5.0 / 255.0, 51.0 / 255.0, 51.0 / 255.0];
                let b = [10.0 / 255.0, 33.0 / 255.0, 66.0 / 255.0];
                let c = [38.0 / 255.0, 18.0 / 255.0, 87.0 / 255.0];
                if t < 0.52 {
                    let u = t / 0.52;
                    [
                        a[0] + (b[0] - a[0]) * u,
                        a[1] + (b[1] - a[1]) * u,
                        a[2] + (b[2] - a[2]) * u,
                    ]
                } else {
                    let u = (t - 0.52) / 0.48;
                    [
                        b[0] + (c[0] - b[0]) * u,
                        b[1] + (c[1] - b[1]) * u,
                        b[2] + (c[2] - b[2]) * u,
                    ]
                }
            }
            Paint::Solid(rgb) => rgb,
        }
    }

    fn put(&mut self, x: usize, y: usize, rgb: [f32; 3], alpha: f32) {
        if x >= SIZE || y >= SIZE {
            return;
        }
        let offset = (y * SIZE + x) * 4;
        let a = alpha.clamp(0.0, 1.0);
        if a >= 0.999 {
            self.buf[offset] = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
            self.buf[offset + 1] = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
            self.buf[offset + 2] = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            self.buf[offset + 3] = 255;
        } else if a > 0.0 {
            for channel in 0..3 {
                let src = (rgb[channel].clamp(0.0, 1.0) * 255.0).round();
                let dst = f32::from(self.buf[offset + channel]);
                self.buf[offset + channel] = (dst + (src - dst) * a).round() as u8;
            }
            let dst_a = f32::from(self.buf[offset + 3]);
            self.buf[offset + 3] = (dst_a + (255.0 - dst_a) * a).round() as u8;
        }
    }

    fn round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, paint: Paint) {
        let left = (x.floor() as isize).max(0) as usize;
        let top = (y.floor() as isize).max(0) as usize;
        let right = ((x + w).ceil() as isize).min(SIZE as isize).max(0) as usize;
        let bottom = ((y + h).ceil() as isize).min(SIZE as isize).max(0) as usize;
        let r = radius.min(w / 2.0).min(h / 2.0);
        let cx0 = x + r;
        let cx1 = x + w - r;
        let cy0 = y + r;
        let cy1 = y + h - r;
        for py in top..bottom {
            let fy = py as f32 + 0.5;
            let cy = fy.clamp(cy0, cy1);
            for px in left..right {
                let fx = px as f32 + 0.5;
                let cx = fx.clamp(cx0, cx1);
                let dx = fx - cx;
                let dy = fy - cy;
                if dx * dx + dy * dy <= r * r {
                    let rgb = Self::color(paint, fx, fy);
                    self.put(px, py, rgb, 1.0);
                }
            }
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, radius: f32, paint: Paint) {
        let left = ((cx - radius).floor() as isize).max(0) as usize;
        let top = ((cy - radius).floor() as isize).max(0) as usize;
        let right = ((cx + radius).ceil() as isize).min(SIZE as isize).max(0) as usize;
        let bottom = ((cy + radius).ceil() as isize).min(SIZE as isize).max(0) as usize;
        for py in top..bottom {
            let dy = py as f32 + 0.5 - cy;
            for px in left..right {
                let dx = px as f32 + 0.5 - cx;
                if dx * dx + dy * dy <= radius * radius {
                    let rgb = Self::color(paint, px as f32, py as f32);
                    self.put(px, py, rgb, 1.0);
                }
            }
        }
    }

    fn ring(&mut self, cx: f32, cy: f32, radius: f32, width: f32) {
        let outer = radius + width / 2.0;
        let inner = radius - width / 2.0;
        let left = ((cx - outer).floor() as isize).max(0) as usize;
        let top = ((cy - outer).floor() as isize).max(0) as usize;
        let right = ((cx + outer).ceil() as isize).min(SIZE as isize).max(0) as usize;
        let bottom = ((cy + outer).ceil() as isize).min(SIZE as isize).max(0) as usize;
        let ion = [0.373, 0.890, 0.808];
        let violet = [0.706, 0.608, 1.0];
        for py in top..bottom {
            let dy = py as f32 + 0.5 - cy;
            for px in left..right {
                let dx = px as f32 + 0.5 - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= outer && dist >= inner {
                    let t = ((px as f32 - (cx - radius)) + (py as f32 - (cy - radius)))
                        / (4.0 * radius);
                    let t = t.clamp(0.0, 1.0);
                    let rgb = [
                        ion[0] + (violet[0] - ion[0]) * t,
                        ion[1] + (violet[1] - ion[1]) * t,
                        ion[2] + (violet[2] - ion[2]) * t,
                    ];
                    self.put(px, py, rgb, 1.0);
                }
            }
        }
    }

    fn overlay_brand(&mut self, cx: f32, cy: f32, circle_radius: f32, brand: &image::RgbaImage) {
        let side = circle_radius * 2.0;
        let left = ((cx - circle_radius).floor() as isize).max(0) as usize;
        let top = ((cy - circle_radius).floor() as isize).max(0) as usize;
        let right = ((cx + circle_radius).ceil() as isize)
            .min(SIZE as isize)
            .max(0) as usize;
        let bottom = ((cy + circle_radius).ceil() as isize)
            .min(SIZE as isize)
            .max(0) as usize;
        let bw = brand.width() as f32;
        let bh = brand.height() as f32;
        for py in top..bottom {
            let fy = py as f32 + 0.5;
            let dy = fy - cy;
            for px in left..right {
                let fx = px as f32 + 0.5;
                let dx = fx - cx;
                if dx * dx + dy * dy > circle_radius * circle_radius {
                    continue;
                }
                let u = ((fx - (cx - side / 2.0)) / side).clamp(0.0, 0.999);
                let v = ((fy - (cy - side / 2.0)) / side).clamp(0.0, 0.999);
                let sx = (u * bw) as u32;
                let sy = (v * bh) as u32;
                let pixel = brand.get_pixel(sx.min(brand.width() - 1), sy.min(brand.height() - 1));
                let alpha = f32::from(pixel[3]) / 255.0;
                let rgb = [
                    f32::from(pixel[0]) / 255.0,
                    f32::from(pixel[1]) / 255.0,
                    f32::from(pixel[2]) / 255.0,
                ];
                if alpha > 0.0 {
                    self.put(px, py, rgb, alpha);
                }
            }
        }
    }
}

/// Return a 472x472 RGBA PNG for the styled pairing QR code.
pub fn styled_qr_png(link: &str) -> Option<Vec<u8>> {
    let code = QrCode::with_error_correction_level(link.as_bytes(), EcLevel::H).ok()?;
    let count = code.width();
    let colors = code.to_colors();
    let brand = image::load_from_memory(include_bytes!("../assets/brand.png"))
        .ok()?
        .to_rgba8();

    let mut canvas = Canvas::new();
    let scale = SS as f32;
    let final_size = FINAL as f32;
    let cell = final_size / (count as f32 + 8.0);
    let origin = 4.0 * cell;

    canvas.round_rect(
        0.0,
        0.0,
        SIZE as f32,
        SIZE as f32,
        48.0 * scale,
        Paint::Face,
    );

    let is_finder = |row: usize, column: usize| {
        (row < 7 && column < 7)
            || (row < 7 && column >= count - 7)
            || (row >= count - 7 && column < 7)
    };
    let inset = cell * 0.04;
    let module = cell - inset * 2.0;
    let radius = module * 0.28;
    for row in 0..count {
        for column in 0..count {
            if colors[row * count + column] != QrColor::Dark || is_finder(row, column) {
                continue;
            }
            canvas.round_rect(
                (origin + column as f32 * cell + inset) * scale,
                (origin + row as f32 * cell + inset) * scale,
                module * scale,
                module * scale,
                radius * scale,
                Paint::Ink,
            );
        }
    }

    for (row, column) in [(0usize, 0usize), (0, count - 7), (count - 7, 0)] {
        let x = (origin + column as f32 * cell) * scale;
        let y = (origin + row as f32 * cell) * scale;
        canvas.round_rect(
            x,
            y,
            7.0 * cell * scale,
            7.0 * cell * scale,
            1.75 * cell * scale,
            Paint::Ink,
        );
        canvas.round_rect(
            x + cell * scale,
            y + cell * scale,
            5.0 * cell * scale,
            5.0 * cell * scale,
            1.15 * cell * scale,
            Paint::Face,
        );
        canvas.round_rect(
            x + 2.0 * cell * scale,
            y + 2.0 * cell * scale,
            3.0 * cell * scale,
            3.0 * cell * scale,
            0.85 * cell * scale,
            Paint::Ink,
        );
    }

    let center = (origin + count as f32 * cell * 0.5) * scale;
    let badge_radius = cell * 4.6 * scale;
    canvas.circle(center, center, badge_radius, Paint::Ink);
    canvas.ring(center, center, badge_radius, 3.0 * scale);
    canvas.overlay_brand(center, center, badge_radius * 0.94, &brand);

    // Downsample to 472x472 with a box filter.
    let mut rgba = vec![0u8; FINAL * FINAL * 4];
    for y in 0..FINAL {
        for x in 0..FINAL {
            let mut sum = [0u32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let offset = ((y * SS + sy) * SIZE + (x * SS + sx)) * 4;
                    for channel in 0..4 {
                        sum[channel] += u32::from(canvas.buf[offset + channel]);
                    }
                }
            }
            let offset = (y * FINAL + x) * 4;
            for channel in 0..4 {
                rgba[offset + channel] = (sum[channel] / (SS * SS) as u32) as u8;
            }
        }
    }
    let image = image::RgbaImage::from_raw(FINAL as u32, FINAL as u32, rgba)?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn styled_png_is_valid() {
        let bytes = super::styled_qr_png(
            "meshlink://pair?v=1&h=192.168.100.19&p=47802&tp=47800&d=AAECAwQFBgcICQoLDA0ODw",
        )
        .expect("png");
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        let image = image::load_from_memory(&bytes).expect("decode").to_rgba8();
        assert_eq!(image.dimensions(), (472, 472));
    }
}
