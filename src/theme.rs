use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tao::window::{Theme, Window};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackdropMode {
    Solid,
    #[default]
    Mica,
    Acrylic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub preset: String,
    pub bg_primary: String,
    pub bg_surface: String,
    pub text_primary: String,
    pub text_muted: String,
    pub accent: String,
    pub border_color: String,
    pub font_family: String,
    pub font_size: u8,
    pub border_radius: u8,
    pub opacity: u8,
    pub backdrop: BackdropMode,
    pub persist_to_disk: bool,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self::from_preset("engraving")
    }
}

impl ThemeConfig {
    pub fn from_preset(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "engraving" => Self {
                preset: "engraving".into(),
                bg_primary: "#0d0d0d".into(),
                bg_surface: "#181818".into(),
                text_primary: "#fafafa".into(),
                text_muted: "#bcbcbc".into(),
                accent: "#ffffff".into(),
                border_color: "#383838".into(),
                font_family: "'Bahnschrift', 'Segoe UI', sans-serif".into(),
                font_size: 14,
                border_radius: 3,
                opacity: 96,
                backdrop: BackdropMode::Mica,
                persist_to_disk: true,
            },
            "nord" => Self {
                preset: "nord".into(),
                bg_primary: "#242933".into(),
                bg_surface: "#2e3440".into(),
                text_primary: "#eceff4".into(),
                text_muted: "#a3afc2".into(),
                accent: "#88c0d0".into(),
                border_color: "#434c5e".into(),
                font_family: "'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif".into(),
                font_size: 13,
                border_radius: 8,
                opacity: 88,
                backdrop: BackdropMode::Mica,
                persist_to_disk: true,
            },
            "cyberpunk" => Self {
                preset: "cyberpunk".into(),
                bg_primary: "#0c0814".into(),
                bg_surface: "#161024".into(),
                text_primary: "#f5efff".into(),
                text_muted: "#b5a1d8".into(),
                accent: "#ff4d94".into(),
                border_color: "#38245c".into(),
                font_family: "'Cascadia Code', 'Consolas', monospace".into(),
                font_size: 13,
                border_radius: 2,
                opacity: 90,
                backdrop: BackdropMode::Acrylic,
                persist_to_disk: true,
            },
            "minimal" => Self {
                preset: "minimal".into(),
                bg_primary: "#f3f1ec".into(),
                bg_surface: "#fbfaf7".into(),
                text_primary: "#181b1e".into(),
                text_muted: "#525961".into(),
                accent: "#0e606e".into(),
                border_color: "#d7d3c9".into(),
                font_family: "'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif".into(),
                font_size: 13,
                border_radius: 6,
                opacity: 92,
                backdrop: BackdropMode::Mica,
                persist_to_disk: true,
            },
            _ => Self {
                preset: "dark".into(),
                bg_primary: "#12161b".into(),
                bg_surface: "#1a2027".into(),
                text_primary: "#e8eef4".into(),
                text_muted: "#96a5b4".into(),
                accent: "#43c0cc".into(),
                border_color: "#2b343f".into(),
                font_family: "'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif".into(),
                font_size: 13,
                border_radius: 8,
                opacity: 88,
                backdrop: BackdropMode::Mica,
                persist_to_disk: true,
            },
        }
    }

    pub fn sanitized(mut self) -> Self {
        self.font_size = self.font_size.clamp(11, 17);
        self.border_radius = self.border_radius.clamp(0, 18);
        self.opacity = self.opacity.clamp(55, 100);
        self.bg_primary = sanitize_hex(&self.bg_primary, "#12161b");
        self.bg_surface = sanitize_hex(&self.bg_surface, "#1a2027");
        self.text_primary = sanitize_hex(&self.text_primary, "#e8eef4");
        self.text_muted = sanitize_hex(&self.text_muted, "#96a5b4");
        self.accent = sanitize_hex(&self.accent, "#43c0cc");
        self.border_color = sanitize_hex(&self.border_color, "#2b343f");
        if self.font_family.trim().is_empty() {
            self.font_family = "'Segoe UI Variable', 'Segoe UI', system-ui, sans-serif".into();
        }
        self
    }

    /// Determines whether the theme background is dark using relative RGB luminance.
    pub fn is_dark(&self) -> bool {
        let (r, g, b) = parse_hex_rgb(&self.bg_primary).unwrap_or((18, 22, 27));
        let lum = 0.2126 * (r as f32) + 0.7152 * (g as f32) + 0.0722 * (b as f32);
        lum < 140.0
    }

    pub fn config_path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join("VeilBrowser").join("theme.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw)
            .map(Self::sanitized)
            .unwrap_or_default()
    }

    pub fn save_or_remove(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if self.persist_to_disk {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(self) {
                let _ = fs::write(path, json);
            }
        } else if path.exists() {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn apply_window_backdrop(window: &Window, theme: &ThemeConfig) {
    #[cfg(target_os = "windows")]
    {
        let _ = window_vibrancy::clear_mica(window);
        let _ = window_vibrancy::clear_acrylic(window);
        let _ = window_vibrancy::clear_blur(window);

        let dark = theme.is_dark();
        window.set_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
        match theme.backdrop {
            BackdropMode::Mica => {
                if window_vibrancy::apply_mica(window, Some(dark)).is_err() {
                    // Fallback on older Windows 10 builds where Mica is unavailable
                    let (r, g, b) = parse_hex_rgb(&theme.bg_primary).unwrap_or((18, 22, 27));
                    let _ = window_vibrancy::apply_blur(window, Some((r, g, b, 220)));
                }
            }
            BackdropMode::Acrylic => {
                let (r, g, b) = parse_hex_rgb(&theme.bg_primary).unwrap_or((18, 22, 27));
                let alpha = ((theme.opacity as u16 * 255) / 100).clamp(90, 245) as u8;
                let _ = window_vibrancy::apply_acrylic(window, Some((r, g, b, alpha)));
            }
            BackdropMode::Solid => {}
        }
    }
}

fn sanitize_hex(input: &str, fallback: &str) -> String {
    let trimmed = input.trim();
    if parse_hex_rgb(trimmed).is_some() {
        trimmed.to_ascii_lowercase()
    } else {
        fallback.to_string()
    }
}

pub fn parse_hex_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some((r, g, b))
    } else if s.len() == 3 {
        let r = u8::from_str_radix(&s[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&s[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&s[2..3], 16).ok()? * 17;
        Some((r, g, b))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_have_expected_darkness_and_roundtrip_json() {
        let engraving = ThemeConfig::default();
        assert_eq!(engraving.preset, "engraving");
        assert!(engraving.is_dark());
        assert_eq!(engraving.clone().sanitized(), engraving);

        let dark = ThemeConfig::from_preset("dark");
        assert!(dark.is_dark());

        let nord = ThemeConfig::from_preset("nord");
        assert!(nord.is_dark());

        let cyber = ThemeConfig::from_preset("cyberpunk");
        assert!(cyber.is_dark());
        assert_eq!(cyber.backdrop, BackdropMode::Acrylic);

        let minimal = ThemeConfig::from_preset("minimal");
        assert!(!minimal.is_dark());

        let json = serde_json::to_string(&cyber).unwrap();
        let decoded: ThemeConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(cyber, decoded);
    }

    #[test]
    fn sanitize_clamps_out_of_bounds_values() {
        let custom = ThemeConfig {
            font_size: 99,
            border_radius: 250,
            opacity: 5,
            accent: "not-a-color".into(),
            ..Default::default()
        };

        let clean = custom.sanitized();
        assert_eq!(clean.font_size, 17);
        assert_eq!(clean.border_radius, 18);
        assert_eq!(clean.opacity, 55);
        assert_eq!(clean.accent, "#43c0cc");
    }
}
