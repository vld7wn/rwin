//! RWin visual tokens and bounded software glass composition.

#![forbid(unsafe_code)]

pub mod glass;
pub mod history;

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Color(pub u8, pub u8, pub u8);

impl Color {
    pub fn contrast_ratio(self, other: Self) -> f64 {
        fn luminance(Color(r, g, b): Color) -> f64 {
            fn channel(value: u8) -> f64 {
                let srgb = f64::from(value) / 255.0;
                if srgb <= 0.04045 {
                    srgb / 12.92
                } else {
                    ((srgb + 0.055) / 1.055).powf(2.4)
                }
            }
            0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
        }
        let a = luminance(self);
        let b = luminance(other);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Quality {
    High,
    Balanced,
    Solid,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Motion {
    Standard,
    Reduced,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Palette {
    pub background: Color,
    pub solid_surface: Color,
    pub text: Color,
    pub secondary_text: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub border: Color,
    pub focus: Color,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassMaterial {
    pub blur_dp: u16,
    pub surface_opacity: f32,
    pub highlight_opacity: f32,
    pub refraction_enabled: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LayoutTokens {
    pub spacing_dp: [u16; 6],
    pub radius_dp: [u16; 4],
    pub type_sizes_dp: [u16; 4],
    pub focus_ring_dp: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MotionTokens {
    pub fast_ms: u16,
    pub normal_ms: u16,
    pub slow_ms: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub mode: ThemeMode,
    pub quality: Quality,
    pub palette: Palette,
    pub material: GlassMaterial,
    pub layout: LayoutTokens,
    pub motion: MotionTokens,
}

impl Theme {
    /// Provisional original tokens. Contrast is tested on opaque surfaces;
    /// translucent composition still requires testing against real content.
    pub fn new(mode: ThemeMode, quality: Quality, motion: Motion) -> Self {
        let palette = match mode {
            ThemeMode::Light => Palette {
                background: Color(234, 241, 246),
                solid_surface: Color(255, 255, 255),
                text: Color(23, 37, 52),
                secondary_text: Color(73, 88, 103),
                accent: Color(20, 94, 115),
                on_accent: Color(255, 255, 255),
                border: Color(182, 199, 210),
                focus: Color(20, 94, 115),
            },
            ThemeMode::Dark => Palette {
                background: Color(16, 23, 34),
                solid_surface: Color(32, 42, 57),
                text: Color(244, 247, 251),
                secondary_text: Color(174, 186, 201),
                accent: Color(140, 206, 220),
                on_accent: Color(16, 23, 34),
                border: Color(77, 95, 116),
                focus: Color(140, 206, 220),
            },
        };
        let material = match quality {
            Quality::High => GlassMaterial {
                blur_dp: 32,
                surface_opacity: 0.58,
                highlight_opacity: 0.22,
                refraction_enabled: true,
            },
            Quality::Balanced => GlassMaterial {
                blur_dp: 16,
                surface_opacity: 0.82,
                highlight_opacity: 0.11,
                refraction_enabled: false,
            },
            Quality::Solid => GlassMaterial {
                blur_dp: 0,
                surface_opacity: 1.0,
                highlight_opacity: 0.0,
                refraction_enabled: false,
            },
        };
        let motion = match motion {
            Motion::Standard => MotionTokens {
                fast_ms: 100,
                normal_ms: 180,
                slow_ms: 280,
            },
            Motion::Reduced => MotionTokens {
                fast_ms: 0,
                normal_ms: 0,
                slow_ms: 0,
            },
        };
        Self {
            mode,
            quality,
            palette,
            material,
            layout: LayoutTokens {
                spacing_dp: [4, 8, 12, 16, 24, 32],
                radius_dp: [6, 12, 18, 24],
                type_sizes_dp: [13, 15, 20, 28],
                focus_ring_dp: 2,
            },
            motion,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_text_and_accent_contrast_are_at_least_4_5() {
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            let palette = Theme::new(mode, Quality::Solid, Motion::Standard).palette;
            assert!(palette.text.contrast_ratio(palette.solid_surface) >= 4.5);
            assert!(palette.secondary_text.contrast_ratio(palette.solid_surface) >= 4.5);
            assert!(palette.on_accent.contrast_ratio(palette.accent) >= 4.5);
            assert!(palette.focus.contrast_ratio(palette.solid_surface) >= 3.0);
        }
    }

    #[test]
    fn quality_profiles_are_ordered_and_bounded() {
        let high = Theme::new(ThemeMode::Dark, Quality::High, Motion::Standard).material;
        let balanced = Theme::new(ThemeMode::Dark, Quality::Balanced, Motion::Standard).material;
        let solid = Theme::new(ThemeMode::Dark, Quality::Solid, Motion::Standard).material;
        assert!(high.blur_dp > balanced.blur_dp);
        assert!(balanced.blur_dp > solid.blur_dp);
        assert!(high.surface_opacity < balanced.surface_opacity);
        assert!(balanced.surface_opacity < solid.surface_opacity);
        for material in [high, balanced, solid] {
            assert!((0.0..=1.0).contains(&material.surface_opacity));
            assert!((0.0..=1.0).contains(&material.highlight_opacity));
        }
        assert!(high.refraction_enabled);
        assert!(!balanced.refraction_enabled);
        assert!(!solid.refraction_enabled);
        assert_eq!(solid.surface_opacity, 1.0);
        assert_eq!(solid.blur_dp, 0);
    }

    #[test]
    fn reduced_motion_disables_declared_durations() {
        let theme = Theme::new(ThemeMode::Dark, Quality::High, Motion::Reduced);
        assert_eq!(
            theme.motion,
            MotionTokens {
                fast_ms: 0,
                normal_ms: 0,
                slow_ms: 0,
            }
        );
    }
}
