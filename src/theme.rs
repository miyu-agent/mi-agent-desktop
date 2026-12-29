use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32); // 0xRRGGBB

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self(((r as u32) << 16) | ((g as u32) << 8) | (b as u32))
    }

    pub const fn r(self) -> u8 {
        ((self.0 >> 16) & 0xFF) as u8
    }

    pub const fn g(self) -> u8 {
        ((self.0 >> 8) & 0xFF) as u8
    }

    pub const fn b(self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        let s = hex.strip_prefix('#').unwrap_or(hex);
        if s.len() != 6 {
            return None;
        }
        let val = u32::from_str_radix(s, 16).ok()?;
        Some(Self(val))
    }

    pub fn rgba_f32(self, alpha: f32) -> [f32; 4] {
        [
            f32::from(self.r()) / 255.0,
            f32::from(self.g()) / 255.0,
            f32::from(self.b()) / 255.0,
            alpha.clamp(0.0, 1.0),
        ]
    }
}

/// Convert sRGB channel (0..255) to linear (0..1).
fn srgb_to_linear(v: u8) -> f32 {
    let x = f32::from(v) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// Convert linear channel (0..1) to sRGB (0..255).
fn linear_to_srgb(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let y = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (y * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Björn Ottosson's Oklab conversion (matching liuyue-shell/theme/colours.luau).
fn to_oklab(c: Color) -> [f32; 3] {
    let r = srgb_to_linear(c.r());
    let g = srgb_to_linear(c.g());
    let b = srgb_to_linear(c.b());
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn from_oklab(lab: [f32; 3]) -> Color {
    let l_ = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m_ = lab[0] - 0.105_561_346 * lab[1] - 0.063_854_17 * lab[2];
    let s_ = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_5 * lab[2];
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_93 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;
    Color::rgb(linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(b))
}

/// Mix two colors in Oklab space (`t = 0` -> `a`, `t = 1` -> `b`).
pub fn oklab_mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let la = to_oklab(a);
    let lb = to_oklab(b);
    from_oklab([
        la[0] + (lb[0] - la[0]) * t,
        la[1] + (lb[1] - la[1]) * t,
        la[2] + (lb[2] - la[2]) * t,
    ])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

/// 5-level Oklab-tinted surface palette following `liuyue-shell/design/look.md`.
/// Zero hard borders — hierarchy comes from surface depth & gentle tint.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color,
    pub panel: Color,
    pub card: Color,
    pub card_hover: Color,
    pub button: Color,
    pub button_hover: Color,
    pub lit: Color,
    pub code_bg: Color,
    pub text: Color,
    pub text_muted: Color,
    pub primary: Color,
    pub on_primary: Color,
    #[allow(dead_code)]
    pub primary_container: Color,
    #[allow(dead_code)]
    pub secondary: Color,
    pub tertiary: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    #[allow(dead_code)]
    pub danger_bg: Color,
    pub shadow: Color,
    pub is_dark: bool,
    pub from_liuyue: bool,
}

impl Palette {
    /// Load palette dynamically from `~/.local/state/liuyue/{appearance,material}.json`.
    /// Falls back cleanly to built-in Oklab palette if unavailable.
    pub fn load_with_fallback(mode_override: Option<ThemeMode>) -> Self {
        let state_dir = env::var("XDG_STATE_HOME")
            .map(PathBuf::from)
            .ok()
            .or_else(|| env::var("HOME").ok().map(|h| PathBuf::from(h).join(".local/state")))
            .map(|p| p.join("liuyue"));

        let mut detected_mode = ThemeMode::Dark;
        if let Some(dir) = &state_dir
            && let Ok(raw) = fs::read_to_string(dir.join("appearance.json"))
            && let Ok(v) = serde_json::from_str::<Value>(&raw)
            && let Some(t) = v.get("theme").and_then(Value::as_str)
        {
            detected_mode = if t == "light" {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
        }
        let mode = mode_override.unwrap_or(detected_mode);

        if let Some(dir) = &state_dir
            && let Ok(raw) = fs::read_to_string(dir.join("material.json"))
            && let Ok(v) = serde_json::from_str::<Value>(&raw)
            && let Some(p) = Self::from_material_json(&v, mode)
        {
            return p;
        }
        Self::fallback(mode)
    }

    fn from_material_json(root: &Value, mode: ThemeMode) -> Option<Self> {
        let key = match mode {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        };
        let s = root.get(key)?;
        let c = |k: &str| s.get(k).and_then(Value::as_str).and_then(Color::from_hex);

        let lowest = c("surface_container_lowest")?;
        let low = c("surface_container_low")?;
        let high = c("surface_container_high")?;
        let highest = c("surface_container_highest")?;
        let primary = c("primary")?;
        let on_primary = c("on_primary")?;
        let primary_container = c("primary_container")?;
        let secondary = c("secondary")?;
        let secondary_container = c("secondary_container")?;
        let tertiary = c("tertiary").unwrap_or(primary);
        let text = c("on_surface")?;
        let text_muted = c("on_surface_variant")?;
        let danger = c("error")?;
        let danger_bg = c("error_container")?;
        let bg = c("background").unwrap_or(lowest);

        match mode {
            ThemeMode::Dark => {
                // Exact ratios from liuyue-shell/design/look.md
                let panel = oklab_mix(lowest, primary_container, 0.20);
                let card = oklab_mix(low, primary_container, 0.36);
                let card_hover = oklab_mix(high, primary_container, 0.44);
                let button = oklab_mix(high, primary_container, 0.46);
                let button_hover = oklab_mix(highest, primary_container, 0.56);
                let lit = oklab_mix(highest, primary_container, 0.72);
                let code_bg = oklab_mix(lowest, bg, 0.35);
                Some(Self {
                    bg: oklab_mix(bg, panel, 0.45),
                    panel,
                    card,
                    card_hover,
                    button,
                    button_hover,
                    lit,
                    code_bg,
                    text,
                    text_muted,
                    primary,
                    on_primary,
                    primary_container,
                    secondary,
                    tertiary,
                    success: Color::rgb(112, 214, 160),
                    warning: Color::rgb(240, 194, 102),
                    danger,
                    danger_bg,
                    shadow: Color::rgb(0, 0, 0),
                    is_dark: true,
                    from_liuyue: true,
                })
            }
            ThemeMode::Light => {
                let white = Color::rgb(255, 255, 255);
                let panel = white;
                let card = oklab_mix(white, secondary_container, 0.44);
                let card_hover = oklab_mix(white, secondary_container, 0.60);
                let button = oklab_mix(white, secondary_container, 0.82);
                let button_hover = secondary_container;
                let lit = oklab_mix(white, secondary_container, 0.96);
                let code_bg = oklab_mix(bg, secondary_container, 0.30);
                Some(Self {
                    bg: oklab_mix(bg, white, 0.35),
                    panel,
                    card,
                    card_hover,
                    button,
                    button_hover,
                    lit,
                    code_bg,
                    text,
                    text_muted,
                    primary,
                    on_primary,
                    primary_container,
                    secondary,
                    tertiary,
                    success: Color::rgb(26, 146, 92),
                    warning: Color::rgb(196, 128, 18),
                    danger,
                    danger_bg,
                    shadow: Color::rgb(24, 34, 48),
                    is_dark: false,
                    from_liuyue: true,
                })
            }
        }
    }

    pub fn fallback(mode: ThemeMode) -> Self {
        let seed_dark = serde_json::json!({
            "dark": {
                "background": "#101417",
                "surface_container_lowest": "#0b0f12",
                "surface_container_low": "#181c20",
                "surface_container_high": "#262a2e",
                "surface_container_highest": "#313539",
                "primary": "#95cdf7",
                "on_primary": "#00344e",
                "primary_container": "#004b6f",
                "secondary": "#b7c9d9",
                "secondary_container": "#384956",
                "tertiary": "#cec0e8",
                "on_surface": "#e0e3e8",
                "on_surface_variant": "#c1c7ce",
                "error": "#ffb4ab",
                "error_container": "#93000a"
            },
            "light": {
                "background": "#f7f9ff",
                "surface_container_lowest": "#ffffff",
                "surface_container_low": "#f1f4f9",
                "surface_container_high": "#e5e8ed",
                "surface_container_highest": "#e0e3e8",
                "primary": "#266489",
                "on_primary": "#ffffff",
                "primary_container": "#c9e6ff",
                "secondary": "#50606e",
                "secondary_container": "#d3e5f5",
                "tertiary": "#64597b",
                "on_surface": "#181c20",
                "on_surface_variant": "#41474d",
                "error": "#ba1a1a",
                "error_container": "#ffdad6"
            }
        });
        let mut p = Self::from_material_json(&seed_dark, mode).expect("static fallback palette");
        p.from_liuyue = false;
        p
    }
}
