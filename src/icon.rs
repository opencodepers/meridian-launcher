//! opp Launcher's own icon: the Meridian mark (a solid circle with a crisp
//! horizontal slit) on a dark rounded tile. The same pixels are used for the
//! window icon and the Windows tray icon, so the launcher never falls back to
//! stock art and needs no binary icon asset.

/// Dark tile behind the mark (Meridian dark `bg`).
const TILE_RGB: [u8; 3] = [0x0B, 0x0B, 0x0C];
/// Hairline rim so the tile reads on a dark taskbar (Meridian `line-strong`).
const RIM_RGB: [u8; 3] = [0x3A, 0x3A, 0x40];
/// The mark itself (Meridian dark `text`).
const MARK_RGB: [u8; 3] = [0xF4, 0xF4, 0xF5];

/// Preferred size for the window icon (title bar and taskbar).
pub const WINDOW_ICON_SIZE: u32 = 64;
/// Preferred size for the Windows notification-area icon.
pub const TRAY_ICON_SIZE: u32 = 32;

/// Render the icon as straight-alpha RGBA pixels of `size` x `size`.
/// `size` is clamped to at least 8 pixels.
pub fn icon_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let size = size.max(8);
    let s = size as f32;
    let samples = 8u32;
    let n = (samples * samples) as f32;
    let half = s / 2.0;
    let tile_radius = 0.22 * s;
    let rim = (s * 0.024).clamp(0.6, 2.0);
    // Same proportions as the top-bar mark: a circle with a horizontal slit.
    let mark_d = 0.64 * s;
    let mark_r = mark_d * 26.0 / 56.0;
    // Keep the slit at least 2px tall on the 32px tray icon so it stays a
    // clean cut instead of a grey line.
    let slit_half_h = (mark_d * 4.0 / 56.0).max(s * 0.0625) / 2.0;
    let slit_half_w = mark_d * 0.5 + s * 0.05;

    let mut rgba = vec![0u8; (size as usize) * (size as usize) * 4];
    for y in 0..size {
        for x in 0..size {
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut a = 0.0f32;
            for sy in 0..samples {
                for sx in 0..samples {
                    let px = x as f32 + (sx as f32 + 0.5) / samples as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / samples as f32;
                    let dx = px - half;
                    let dy = py - half;

                    // Signed distance to a rounded square centred on the icon.
                    let qx = dx.abs() - (half - tile_radius);
                    let qy = dy.abs() - (half - tile_radius);
                    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                    let tile_sdf = outside + qx.max(qy).min(0.0) - tile_radius;
                    if tile_sdf >= 0.0 {
                        continue;
                    }

                    let in_circle = (dx * dx + dy * dy).sqrt() <= mark_r;
                    let in_slit = dy.abs() <= slit_half_h && dx.abs() <= slit_half_w;
                    let color = if in_circle && !in_slit {
                        MARK_RGB
                    } else if tile_sdf > -rim {
                        RIM_RGB
                    } else {
                        TILE_RGB
                    };
                    r += color[0] as f32;
                    g += color[1] as f32;
                    b += color[2] as f32;
                    a += 1.0;
                }
            }
            let index = ((y * size + x) * 4) as usize;
            if a > 0.0 {
                rgba[index] = (r / a).round().clamp(0.0, 255.0) as u8;
                rgba[index + 1] = (g / a).round().clamp(0.0, 255.0) as u8;
                rgba[index + 2] = (b / a).round().clamp(0.0, 255.0) as u8;
                rgba[index + 3] = (a / n * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    (rgba, size, size)
}

/// The launcher icon as egui icon data, for the window title bar and taskbar.
pub fn egui_icon(size: u32) -> eframe::egui::IconData {
    let (rgba, width, height) = icon_rgba(size);
    eframe::egui::IconData {
        rgba,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * size + x) * 4) as usize;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    fn is_light(pixel: [u8; 4]) -> bool {
        pixel[3] == 255 && pixel[0] > 200 && pixel[1] > 200 && pixel[2] > 200
    }

    #[test]
    fn icon_is_the_meridian_mark_on_a_dark_tile() {
        for size in [TRAY_ICON_SIZE, WINDOW_ICON_SIZE] {
            let (rgba, w, h) = icon_rgba(size);
            assert_eq!((w, h), (size, size));
            assert_eq!(rgba.len(), (size * size * 4) as usize);

            // Corners stay transparent: only the rounded tile is painted.
            assert_eq!(pixel(&rgba, size, 0, 0)[3], 0);
            assert_eq!(pixel(&rgba, size, size - 1, size - 1)[3], 0);

            // Above the slit the mark is opaque light; the slit itself and
            // the tile around it are dark.
            let above_slit = pixel(&rgba, size, size / 2, size / 4);
            assert!(is_light(above_slit), "mark is light at {size}px");
            let slit = pixel(&rgba, size, size / 2, size / 2);
            assert_eq!(slit[3], 255);
            assert_eq!(&slit[..3], TILE_RGB);
            let tile_corner = pixel(&rgba, size, size / 8, size / 2);
            assert_eq!(tile_corner[3], 255);
            assert_eq!(&tile_corner[..3], TILE_RGB);
        }
        // The top edge of the 64px icon carries the rim between mark and tile.
        let (large, _, _) = icon_rgba(WINDOW_ICON_SIZE);
        let rim = pixel(&large, WINDOW_ICON_SIZE, WINDOW_ICON_SIZE / 2, 0);
        assert_eq!(rim[3], 255);
        assert_eq!(&rim[..3], RIM_RGB);
    }

    #[test]
    fn icon_is_deterministic_and_scales() {
        assert_eq!(icon_rgba(32).0, icon_rgba(32).0);
        let (tray, _, _) = icon_rgba(TRAY_ICON_SIZE);
        let (window, _, _) = icon_rgba(WINDOW_ICON_SIZE);
        assert_ne!(tray, window);
        let (small, size, _) = icon_rgba(16);
        assert_eq!(size, 16);
        assert!(is_light(pixel(&small, 16, 8, 4)));
        // The rounded tile edge is antialiased: some pixels are partly covered.
        assert!(small
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[3] > 0 && px[3] < 255));
        // Pixels outside the tile are fully transparent.
        assert_eq!(pixel(&small, 16, 0, 0)[3], 0);
        assert_eq!(pixel(&small, 16, 15, 15)[3], 0);
    }

    #[test]
    fn tiny_sizes_are_clamped() {
        let (rgba, w, h) = icon_rgba(1);
        assert_eq!((w, h), (8, 8));
        assert_eq!(rgba.len(), 8 * 8 * 4);
    }
}
