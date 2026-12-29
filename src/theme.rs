use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn from_hex(s: &str) -> Option<Self> {
        let hex = s.trim().trim_start_matches('#');
        if hex.len() != 6 {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Self { r, g, b })
    }

    pub fn to_xrgb(self) -> u32 {
        (u32::from(self.r) << 16) | (u32::from(self.g) << 8) | u32::from(self.b)
    }

    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        Self {
            r: (f32::from(self.r) * inv + f32::from(other.r) * t).round() as u8,
            g: (f32::from(self.g) * inv + f32::from(other.g) * t).round() as u8,
            b: (f32::from(self.b) * inv + f32::from(other.b) * t).round() as u8,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

/// Restrained TUI-inspired palette (litemiyu yujian aesthetic).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color,
    pub sidebar_bg: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub surface_active: Color,
    pub border: Color,
    pub border_focus: Color,
    pub code_bg: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub user_bar: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub is_dark: bool,
}

impl Palette {
    pub fn load(override_mode: Option<ThemeMode>) -> Self {
        let state_dir = env::var("XDG_STATE_HOME")
            .map(PathBuf::from)
            .ok()
            .or_else(|| env::var("HOME").ok().map(|h| PathBuf::from(h).join(".local/state")));

        let mut is_dark = match override_mode {
            Some(ThemeMode::Dark) => true,
            Some(ThemeMode::Light) => false,
            None => true,
        };
        let mut accent_override: Option<Color> = None;

        if let Some(dir) = state_dir {
            let app_path = dir.join("liuyue/appearance.json");
            if let Ok(raw) = fs::read_to_string(&app_path)
                && let Ok(val) = serde_json::from_str::<Value>(&raw)
            {
                if override_mode.is_none()
                    && let Some(t) = val.get("theme").and_then(Value::as_str)
                {
                    is_dark = t != "light";
                }
                let key = if is_dark { "dark" } else { "light" };
                let mat_path = dir.join("liuyue/material.json");
                if let Ok(mraw) = fs::read_to_string(&mat_path)
                    && let Ok(mval) = serde_json::from_str::<Value>(&mraw)
                    && let Some(hex) = mval
                        .get(key)
                        .and_then(|k| k.get("primary"))
                        .and_then(Value::as_str)
                {
                    accent_override = Color::from_hex(hex);
                }
            }
        }

        if is_dark {
            let accent = accent_override.unwrap_or(Color::rgb(122, 184, 245));
            let bg = Color::rgb(17, 19, 23);
            Self {
                bg,
                sidebar_bg: Color::rgb(13, 15, 19),
                surface: Color::rgb(24, 27, 33),
                surface_hover: Color::rgb(31, 35, 43),
                surface_active: bg.mix(accent, 0.16),
                border: Color::rgb(42, 47, 57),
                border_focus: accent.mix(Color::rgb(255, 255, 255), 0.15),
                code_bg: Color::rgb(21, 24, 30),
                text: Color::rgb(228, 232, 239),
                text_dim: Color::rgb(148, 156, 170),
                text_faint: Color::rgb(102, 110, 124),
                accent,
                user_bar: accent,
                success: Color::rgb(118, 206, 148),
                warning: Color::rgb(235, 189, 108),
                danger: Color::rgb(238, 116, 122),
                is_dark: true,
            }
        } else {
            let accent = accent_override.unwrap_or(Color::rgb(43, 108, 176));
            let bg = Color::rgb(248, 249, 251);
            Self {
                bg,
                sidebar_bg: Color::rgb(240, 242, 246),
                surface: Color::rgb(255, 255, 255),
                surface_hover: Color::rgb(233, 237, 243),
                surface_active: bg.mix(accent, 0.14),
                border: Color::rgb(214, 220, 230),
                border_focus: accent,
                code_bg: Color::rgb(239, 242, 247),
                text: Color::rgb(28, 32, 39),
                text_dim: Color::rgb(96, 105, 120),
                text_faint: Color::rgb(138, 147, 162),
                accent,
                user_bar: accent,
                success: Color::rgb(34, 134, 72),
                warning: Color::rgb(176, 118, 20),
                danger: Color::rgb(196, 56, 64),
                is_dark: false,
            }
        }
    }
}
