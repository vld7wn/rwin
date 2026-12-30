//! Low-resolution, cached, scene-local glass. No desktop capture or render loop.
//! The caller owns the cache and invalidates it only on geometry/theme changes.

use crate::{Color, Theme, ThemeMode};

pub const MAX_WIDTH: u32 = 480;
pub const MAX_HEIGHT: u32 = 270;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Panel {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub radius: i32,
}

#[derive(Debug)]
pub struct GlassFrame {
    pub width: u32,
    pub height: u32,
    /// Top-down Windows DIB-compatible 0x00RRGGBB pixels.
    pub pixels: Vec<u32>,
}

fn pack(Color(r, g, b): Color) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}
fn unpack(p: u32) -> Color {
    Color((p >> 16) as u8, (p >> 8) as u8, p as u8)
}
fn blend(a: Color, b: Color, weight: f32) -> Color {
    let w = weight.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * w).round() as u8;
    Color(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

// Separable bounded box blur. Intermediate buffers are dropped after caching.
fn blur(src: &[u32], w: usize, h: usize, r: usize) -> Vec<u32> {
    let pass = |input: &[u32], horizontal: bool| {
        let mut out = vec![0; input.len()];
        for y in 0..h {
            for x in 0..w {
                let (mut sums, mut count) = ([0_u32; 3], 0_u32);
                for k in 0..=r * 2 {
                    let offset = k as isize - r as isize;
                    let sx = if horizontal { (x as isize + offset).clamp(0, w as isize - 1) as usize } else { x };
                    let sy = if horizontal { y } else { (y as isize + offset).clamp(0, h as isize - 1) as usize };
                    let Color(red, green, blue) = unpack(input[sy * w + sx]);
                    sums[0] += u32::from(red);
                    sums[1] += u32::from(green);
                    sums[2] += u32::from(blue);
                    count += 1;
                }
                out[y * w + x] = pack(Color((sums[0] / count) as u8, (sums[1] / count) as u8, (sums[2] / count) as u8));
            }
        }
        out
    };
    pass(&pass(src, true), false)
}

fn signed_distance(p: Panel, x: f32, y: f32) -> f32 {
    let half_w = p.width as f32 * 0.5;
    let half_h = p.height as f32 * 0.5;
    let radius = (p.radius.max(0) as f32).min(half_w).min(half_h);
    let qx = (x - (p.x as f32 + half_w)).abs() - half_w + radius;
    let qy = (y - (p.y as f32 + half_h)).abs() - half_h + radius;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
}

impl GlassFrame {
    pub fn render(client_width: u32, client_height: u32, panels: &[Panel], theme: Theme) -> Self {
        let cw = client_width.max(1);
        let ch = client_height.max(1);
        let scale = 2_u32.max(cw.div_ceil(MAX_WIDTH)).max(ch.div_ceil(MAX_HEIGHT));
        let width = cw.div_ceil(scale);
        let height = ch.div_ceil(scale);
        let (w, h) = (width as usize, height as usize);
        let (cool, warm) = match theme.mode {
            ThemeMode::Dark => (Color(26, 76, 91), Color(55, 39, 81)),
            ThemeMode::Light => (Color(192, 229, 234), Color(221, 216, 240)),
        };
        let mut scene = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let nx = x as f32 / w as f32;
                let ny = y as f32 / h as f32;
                let glow = |cx: f32, cy: f32| (1.0 - ((nx - cx).powi(2) + (ny - cy).powi(2)) * 2.4).max(0.0);
                let base = blend(theme.palette.background, cool, glow(0.05, 0.1) * 0.65);
                scene.push(pack(blend(base, warm, glow(0.9, 0.9) * 0.55)));
            }
        }
        let radius = if theme.material.blur_dp == 0 { 0 } else {
            (u32::from(theme.material.blur_dp) / scale).clamp(1, 8) as usize
        };
        let blurred = (radius > 0).then(|| blur(&scene, w, h, radius));
        let mut pixels = scene;
        for &panel in panels {
            if panel.width <= 0 || panel.height <= 0 { continue; }
            for y in 0..h {
                let cy = (y as f32 + 0.5) * ch as f32 / h as f32;
                if cy < panel.y as f32 - scale as f32 || cy > (panel.y as f32 + panel.height as f32 + scale as f32) { continue; }
                for x in 0..w {
                    let cx = (x as f32 + 0.5) * cw as f32 / w as f32;
                    let distance = signed_distance(panel, cx, cy);
                    let coverage = (0.5 - distance / scale as f32).clamp(0.0, 1.0);
                    if coverage == 0.0 { continue; }
                    let mut sample_x = x;
                    if theme.material.refraction_enabled && distance > -12.0 {
                        // Only the app's own scene is sampled; no desktop pixels.
                        sample_x = if cx < panel.x as f32 + panel.width as f32 * 0.5 {
                            x.saturating_add(2).min(w - 1)
                        } else { x.saturating_sub(2) };
                    }
                    let index = y * w + x;
                    let surface_source = blurred.as_ref().map_or(pixels[index], |b| b[y * w + sample_x]);
                    let base = blend(unpack(surface_source), theme.palette.solid_surface, theme.material.surface_opacity);
                    let edge = (1.0 - distance.abs() / (scale as f32 * 1.3)).clamp(0.0, 1.0);
                    let top = (1.0 - (cy - panel.y as f32) / panel.height as f32).clamp(0.0, 1.0);
                    let lit = blend(base, theme.palette.border, edge * 0.7);
                    let lit = blend(lit, Color(255,255,255), top * theme.material.highlight_opacity * 0.45);
                    pixels[index] = pack(blend(unpack(pixels[index]), lit, coverage));
                }
            }
        }
        Self { width, height, pixels }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Motion, Quality};
    fn theme(quality: Quality) -> Theme { Theme::new(ThemeMode::Dark, quality, Motion::Reduced) }
    #[test]
    fn memory_is_bounded_even_for_large_windows() {
        let f = GlassFrame::render(7680, 4320, &[], theme(Quality::Solid));
        assert!(f.width <= MAX_WIDTH && f.height <= MAX_HEIGHT);
        assert!(f.pixels.len() * 4 <= 480 * 270 * 4);
    }
    #[test]
    fn panels_change_scene_and_quality_has_effect() {
        let panels = [Panel { x: 8, y: 8, width: 140, height: 100, radius: 16 }];
        let none = GlassFrame::render(160, 120, &[], theme(Quality::Balanced));
        let solid = GlassFrame::render(160, 120, &panels, theme(Quality::Solid));
        let glass = GlassFrame::render(160, 120, &panels, theme(Quality::Balanced));
        assert_ne!(none.pixels, glass.pixels);
        assert_ne!(solid.pixels, glass.pixels);
        assert_eq!(glass.pixels, GlassFrame::render(160, 120, &panels, theme(Quality::Balanced)).pixels);
    }
    #[test]
    fn degenerate_geometry_is_safe() {
        let f = GlassFrame::render(0, 0, &[Panel { x: 0, y: 0, width: 0, height: -10, radius: 8 }], theme(Quality::High));
        assert_eq!(f.pixels.len(), 1);
    }
}
