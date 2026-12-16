//! Starfield background matching the macOS SwiftUI canvas.

fn noise(value: f32) -> f32 {
    let raw = (value * 12.9898).sin() * 43758.5453;
    raw - raw.floor()
}

fn blend(pixel: &mut [u8; 4], color: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    for channel in 0..3 {
        let dst = f32::from(pixel[channel]) / 255.0;
        let out = dst + (color[channel] - dst) * a;
        pixel[channel] = (out.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// Renders the ink background, a soft ion glow near the top, and 36 slow stars.
pub fn starfield_png(width: u32, height: u32) -> Vec<u8> {
    let w = width as f32;
    let h = height as f32;
    let mut pixels = vec![[6u8, 8u8, 12u8, 255u8]; (width * height) as usize];
    let ion = [0.373, 0.890, 0.808];

    // Radial ion wash centred at (45%, 5%), radius 420.
    let cx = w * 0.45;
    let cy = h * 0.05;
    for y in 0..height {
        for x in 0..width {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < 420.0 {
                let alpha = 0.045 * (1.0 - dist / 420.0);
                let index = (y * width + x) as usize;
                blend(&mut pixels[index], ion, alpha);
            }
        }
    }

    // 36 white stars, matching the Swift noise positions at t = 0.
    for index in 0..36 {
        let i = index as f32;
        let unit_x = noise(i * 13.0 + 7.0);
        let unit_y = noise(i * 29.0 + 3.0);
        let x = unit_x * w;
        let y = unit_y * h;
        let brightness = 0.05 + 0.15 * (0.5 + 0.5 * i.sin());
        let radius = 0.5 + noise(i * 17.0) * 0.9;
        let min_x = ((x - radius - 1.0).floor() as i32).max(0);
        let max_x = ((x + radius + 1.0).ceil() as i32).min(width as i32 - 1);
        let min_y = ((y - radius - 1.0).floor() as i32).max(0);
        let max_y = ((y + radius + 1.0).ceil() as i32).min(height as i32 - 1);
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let dx = px as f32 + 0.5 - x;
                let dy = py as f32 + 0.5 - y;
                let dist = (dx * dx + dy * dy).sqrt();
                let coverage = (radius + 0.5 - dist).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    let index = (py as u32 * width + px as u32) as usize;
                    blend(&mut pixels[index], [1.0, 1.0, 1.0], brightness * coverage);
                }
            }
        }
    }

    // One ion spark.
    let spark_x = w * 0.68;
    let spark_y = h * 0.22;
    for py in (spark_y - 2.0).floor() as i32..=(spark_y + 2.0).ceil() as i32 {
        for px in (spark_x - 2.0).floor() as i32..=(spark_x + 2.0).ceil() as i32 {
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let dx = px as f32 + 0.5 - spark_x;
            let dy = py as f32 + 0.5 - spark_y;
            if dx * dx + dy * dy <= 1.0 {
                let index = (py as u32 * width + px as u32) as usize;
                blend(&mut pixels[index], ion, 0.45);
            }
        }
    }

    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for pixel in pixels {
        rgba.extend_from_slice(&pixel);
    }
    let image = image::RgbaImage::from_raw(width, height, rgba).expect("starfield buffer");
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("encode starfield");
    png.into_inner()
}

pub fn starfield_asset() -> std::sync::Arc<gpui::Image> {
    let bytes = starfield_png(960, 720);
    std::sync::Arc::new(gpui::Image {
        format: gpui::ImageFormat::Png,
        bytes,
        id: 0x5354_4152_4649_454c,
    })
}
