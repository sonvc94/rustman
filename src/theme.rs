//! User settings (theme, accent and main colours) and their application to egui.

use egui::{Color32, CornerRadius, Stroke, Theme, Visuals};
use serde::{Deserialize, Serialize};

pub const SETTINGS_FILE: &str = "settings.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

/// Main colours of one theme, editable in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    /// Main working area.
    pub background: [u8; 3],
    /// Sidebar, header and dialogs.
    pub surface: [u8; 3],
    /// Text fields and code areas.
    pub input: [u8; 3],
    pub border: [u8; 3],
    pub text: [u8; 3],
    pub text_secondary: [u8; 3],
}

impl Palette {
    pub const DARK: Palette = Palette {
        background: [0x21, 0x21, 0x21],
        surface: [0x1a, 0x1a, 0x1a],
        input: [0x2b, 0x2b, 0x2b],
        border: [0x3a, 0x3a, 0x3a],
        text: [0xf0, 0xf0, 0xf0],
        text_secondary: [0xa6, 0xa6, 0xa6],
    };

    pub const LIGHT: Palette = Palette {
        background: [0xff, 0xff, 0xff],
        surface: [0xf7, 0xf7, 0xf7],
        input: [0xff, 0xff, 0xff],
        border: [0xe0, 0xe0, 0xe0],
        text: [0x21, 0x21, 0x21],
        text_secondary: [0x6b, 0x6b, 0x6b],
    };
}

impl Default for Palette {
    fn default() -> Self {
        Palette::DARK
    }
}

/// Built-in accent choices offered in Settings.
pub const ACCENT_PRESETS: [(&str, [u8; 3]); 6] = [
    ("Ember", [0xf2, 0x6b, 0x3a]),
    ("Ocean", [0x2f, 0x80, 0xed]),
    ("Forest", [0x27, 0xae, 0x60]),
    ("Violet", [0x8e, 0x5c, 0xd9]),
    ("Rose", [0xe0, 0x4f, 0x8a]),
    ("Teal", [0x13, 0xa8, 0xa8]),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub accent: [u8; 3],
    pub light: Palette,
    pub dark: Palette,
    /// UI zoom factor.
    pub zoom: f32,
    /// SSL verification, timeout and redirects for sends and load runs.
    pub request: rustman_core::RequestSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            accent: ACCENT_PRESETS[0].1,
            light: Palette::LIGHT,
            dark: Palette::DARK,
            zoom: 1.0,
            request: rustman_core::RequestSettings::default(),
        }
    }
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Resolved colours used by custom-painted parts of the UI.
#[derive(Debug, Clone, Copy)]
pub struct Colors {
    pub dark: bool,
    pub accent: Color32,
    pub on_accent: Color32,
    pub background: Color32,
    pub surface: Color32,
    pub input: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub hover: Color32,
    pub success: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub var_known: Color32,
    pub var_unknown: Color32,
    pub json_key: Color32,
    pub json_string: Color32,
    pub json_number: Color32,
    pub json_literal: Color32,
}

impl Settings {
    pub fn palette(&self) -> &Palette {
        match self.theme {
            ThemeMode::Light => &self.light,
            ThemeMode::Dark => &self.dark,
        }
    }

    pub fn palette_mut(&mut self) -> &mut Palette {
        match self.theme {
            ThemeMode::Light => &mut self.light,
            ThemeMode::Dark => &mut self.dark,
        }
    }

    pub fn colors(&self) -> Colors {
        let p = self.palette();
        let dark = self.theme == ThemeMode::Dark;
        let accent = rgb(self.accent);
        let luminance =
            0.299 * accent.r() as f32 + 0.587 * accent.g() as f32 + 0.114 * accent.b() as f32;
        let background = rgb(p.background);
        let text = rgb(p.text);
        Colors {
            dark,
            accent,
            on_accent: if luminance > 170.0 {
                Color32::BLACK
            } else {
                Color32::WHITE
            },
            background,
            surface: rgb(p.surface),
            input: rgb(p.input),
            border: rgb(p.border),
            text,
            text_secondary: rgb(p.text_secondary),
            hover: mix(background, text, 0.08),
            success: if dark {
                Color32::from_rgb(0x4c, 0xc3, 0x8a)
            } else {
                Color32::from_rgb(0x00, 0x7f, 0x31)
            },
            warning: if dark {
                Color32::from_rgb(0xff, 0xc1, 0x4d)
            } else {
                Color32::from_rgb(0xad, 0x7a, 0x03)
            },
            error: if dark {
                Color32::from_rgb(0xf7, 0x7b, 0x6e)
            } else {
                Color32::from_rgb(0xc4, 0x2b, 0x1c)
            },
            var_known: accent,
            var_unknown: if dark {
                Color32::from_rgb(0xff, 0x6b, 0x6b)
            } else {
                Color32::from_rgb(0xd0, 0x1f, 0x1f)
            },
            json_key: if dark {
                Color32::from_rgb(0x9c, 0xdc, 0xfe)
            } else {
                Color32::from_rgb(0x04, 0x51, 0xa5)
            },
            json_string: if dark {
                Color32::from_rgb(0xce, 0x91, 0x78)
            } else {
                Color32::from_rgb(0xa3, 0x15, 0x15)
            },
            json_number: if dark {
                Color32::from_rgb(0xb5, 0xce, 0xa8)
            } else {
                Color32::from_rgb(0x09, 0x86, 0x58)
            },
            json_literal: if dark {
                Color32::from_rgb(0x56, 0x9c, 0xd6)
            } else {
                Color32::from_rgb(0x00, 0x00, 0xff)
            },
        }
    }

    /// Applies the current theme to egui.
    pub fn apply(&self, ctx: &egui::Context) {
        let c = self.colors();
        let theme = if c.dark { Theme::Dark } else { Theme::Light };
        let mut v = if c.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let radius = CornerRadius::same(4);
        v.panel_fill = c.background;
        v.window_fill = c.surface;
        v.window_stroke = Stroke::new(1.0, c.border);
        v.extreme_bg_color = c.input;
        v.text_edit_bg_color = Some(c.input);
        v.faint_bg_color = mix(c.background, c.text, 0.03);
        v.code.bg_color = c.input;
        v.hyperlink_color = c.accent;
        v.selection.bg_fill = c.accent.linear_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, c.accent);
        v.warn_fg_color = c.warning;
        v.error_fg_color = c.error;
        v.window_corner_radius = CornerRadius::same(8);
        v.menu_corner_radius = CornerRadius::same(6);

        let button = mix(c.background, c.text, 0.07);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = c.background;
        w.noninteractive.weak_bg_fill = c.background;
        w.noninteractive.bg_stroke = Stroke::new(1.0, c.border);
        w.noninteractive.fg_stroke = Stroke::new(1.0, c.text);
        w.noninteractive.corner_radius = radius;

        w.inactive.bg_fill = c.input;
        w.inactive.weak_bg_fill = button;
        w.inactive.bg_stroke = Stroke::new(1.0, c.border);
        w.inactive.fg_stroke = Stroke::new(1.0, c.text);
        w.inactive.corner_radius = radius;

        w.hovered.bg_fill = mix(c.input, c.text, 0.08);
        w.hovered.weak_bg_fill = mix(c.background, c.text, 0.12);
        w.hovered.bg_stroke = Stroke::new(1.0, mix(c.border, c.text, 0.25));
        w.hovered.fg_stroke = Stroke::new(1.5, c.text);
        w.hovered.corner_radius = radius;

        w.active.bg_fill = mix(c.input, c.text, 0.14);
        w.active.weak_bg_fill = mix(c.background, c.text, 0.16);
        w.active.bg_stroke = Stroke::new(1.0, c.accent);
        w.active.fg_stroke = Stroke::new(2.0, c.text);
        w.active.corner_radius = radius;

        w.open.bg_fill = c.input;
        w.open.weak_bg_fill = mix(c.background, c.text, 0.12);
        w.open.bg_stroke = Stroke::new(1.0, c.accent);
        w.open.fg_stroke = Stroke::new(1.0, c.text);
        w.open.corner_radius = radius;

        ctx.set_theme(theme);
        ctx.set_visuals_of(theme, v);
        ctx.style_mut_of(theme, |s| {
            use egui::{FontFamily, FontId, TextStyle};
            s.spacing.item_spacing = egui::vec2(8.0, 6.0);
            s.spacing.button_padding = egui::vec2(10.0, 4.0);
            s.spacing.interact_size.y = 26.0;
            s.text_styles = [
                (
                    TextStyle::Small,
                    FontId::new(11.0, FontFamily::Proportional),
                ),
                (TextStyle::Body, FontId::new(13.5, FontFamily::Proportional)),
                (
                    TextStyle::Button,
                    FontId::new(13.5, FontFamily::Proportional),
                ),
                (
                    TextStyle::Heading,
                    FontId::new(17.0, FontFamily::Proportional),
                ),
                (
                    TextStyle::Monospace,
                    FontId::new(13.0, FontFamily::Monospace),
                ),
            ]
            .into();
        });
        ctx.set_zoom_factor(self.zoom.clamp(0.6, 2.0));
    }
}

/// Colour of an HTTP method label.
pub fn method_color(method: rustman_core::Method, dark: bool) -> Color32 {
    use rustman_core::Method::*;
    let (d, l) = match method {
        Get => ([0x6b, 0xdd, 0x9a], [0x00, 0x7f, 0x31]),
        Post => ([0xff, 0xe4, 0x7e], [0xad, 0x7a, 0x03]),
        Put => ([0x74, 0xae, 0xf6], [0x00, 0x53, 0xb8]),
        Patch => ([0xc0, 0xa8, 0xe1], [0x62, 0x34, 0x97]),
        Delete => ([0xf7, 0x9a, 0x8e], [0x8e, 0x1a, 0x10]),
        Head => ([0x6b, 0xdd, 0x9a], [0x00, 0x7f, 0x31]),
        Options => ([0xf1, 0x5e, 0xb0], [0xa6, 0x14, 0x68]),
    };
    rgb(if dark { d } else { l })
}

/// Colour for an HTTP status code.
pub fn status_color(status: u16, c: &Colors) -> Color32 {
    match status {
        200..=299 => c.success,
        300..=399 => c.json_literal,
        400..=499 => c.warning,
        _ => c.error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_json_roundtrip_and_defaults() {
        let mut s = Settings {
            theme: ThemeMode::Light,
            accent: [1, 2, 3],
            ..Default::default()
        };
        s.palette_mut().background = [9, 9, 9];
        let text = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(back, s);
        assert_eq!(back.light.background, [9, 9, 9]);
        // Missing fields fall back to defaults (forward compatibility).
        let partial: Settings = serde_json::from_str(r#"{"theme":"Light"}"#).unwrap();
        assert_eq!(partial.accent, Settings::default().accent);
    }

    #[test]
    fn on_accent_contrast() {
        let s = Settings {
            accent: [255, 255, 200],
            ..Default::default()
        };
        assert_eq!(s.colors().on_accent, Color32::BLACK);
        let s = Settings {
            accent: [20, 20, 120],
            ..Default::default()
        };
        assert_eq!(s.colors().on_accent, Color32::WHITE);
    }
}
