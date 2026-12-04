//! AEONIX's own theme. Read from `${XDG_CONFIG_HOME:-~/.config}/aeonix/theme.toml`
//! at launch. Roles live in a `[colors]` table. Missing file or missing keys fall back to built-in defaults.
//! Colours are `#rrggbb` (the `#` is optional). AEONIX reads nothing but this file.

use std::{fs, io, path::PathBuf};

use ratatui::style::Color;
use serde::Deserialize;

#[derive(Debug, Clone)]
pub struct Theme {
    pub primary: Color,
    pub secondary: Color,
    pub background: Color,
    pub foreground: Color,
    pub muted: Color,
    pub success: Color,
    pub error: Color,
    pub warning: Color,
    pub active: Color,
}

/// Fixed states of a system-management command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Running,
    Success,
    Error,
    Interrupted,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            primary: Color::Rgb(0x89, 0xb4, 0xfa),
            secondary: Color::Rgb(0xcb, 0xa6, 0xf7),
            // `Reset` keeps the terminal's own background/foreground until
            // the user sets an explicit colour.
            background: Color::Reset,
            foreground: Color::Reset,
            muted: Color::Rgb(0x6c, 0x70, 0x86),
            success: Color::Rgb(0xa6, 0xe3, 0xa1),
            error: Color::Rgb(0xf3, 0x8b, 0xa8),
            warning: Color::Rgb(0xf9, 0xe2, 0xaf),
            active: Color::Rgb(0x89, 0xdc, 0xeb),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct ThemeFile {
    colors: Option<Colors>,
}

#[derive(Debug, Default, Deserialize)]
struct Colors {
    primary: Option<String>,
    secondary: Option<String>,
    background: Option<String>,
    foreground: Option<String>,
    muted: Option<String>,
    success: Option<String>,
    error: Option<String>,
    warning: Option<String>,
    active: Option<String>,
}

impl Theme {
    /// Never fails: problems are logged and defaults are used instead.
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };
        match fs::read_to_string(&path) {
            Ok(text) => Self::from_toml(&text).unwrap_or_else(|err| {
                tracing::warn!(?path, %err, "invalid theme file, using defaults");
                Self::default()
            }),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!(?path, %err, "cannot read theme file, using defaults");
                Self::default()
            }
        }
    }

    /// Errors only on TOML syntax problems. An invalid colour value is logged
    /// and that one role keeps its default.
    pub fn from_toml(text: &str) -> Result<Self, String> {
        let file: ThemeFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut t = Self::default();
        let Some(file) = file.colors else {
            tracing::warn!("theme file has no [colors] table, using defaults");
            return Ok(t);
        };
        apply(&mut t.primary, file.primary, "primary");
        apply(&mut t.secondary, file.secondary, "secondary");
        apply(&mut t.background, file.background, "background");
        apply(&mut t.foreground, file.foreground, "foreground");
        apply(&mut t.muted, file.muted, "muted");
        apply(&mut t.success, file.success, "success");
        apply(&mut t.error, file.error, "error");
        apply(&mut t.warning, file.warning, "warning");
        apply(&mut t.active, file.active, "active");
        Ok(t)
    }

    /// Running uses `active`, interrupted uses `warning`.
    pub fn status(&self, status: Status) -> Color {
        match status {
            Status::Running => self.active,
            Status::Success => self.success,
            Status::Error => self.error,
            Status::Interrupted => self.warning,
        }
    }
}

fn apply(slot: &mut Color, value: Option<String>, role: &str) {
    let Some(value) = value else { return };
    match parse_hex(&value) {
        Some(color) => *slot = color,
        None => tracing::warn!(role, value, "invalid colour, expected rrggbb or #rrggbb"),
    }
}

fn parse_hex(s: &str) -> Option<Color> {
    let s = s.trim();
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() != 6 {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some(Color::Rgb(byte(0)?, byte(2)?, byte(4)?))
}

pub fn config_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("aeonix").join("theme.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex() {
        assert_eq!(parse_hex("#ff8000"), Some(Color::Rgb(255, 128, 0)));
        assert_eq!(parse_hex("ff8000"), Some(Color::Rgb(255, 128, 0)));
        assert_eq!(parse_hex("#FFFFFF"), Some(Color::Rgb(255, 255, 255)));
        assert_eq!(parse_hex("#ff80"), None);
        assert_eq!(parse_hex("#gg0000"), None);
        assert_eq!(parse_hex("#ééé"), None);
    }

    #[test]
    fn partial_file_keeps_defaults() {
        let t = Theme::from_toml("[colors]\nprimary = \"#010203\"\nerror = \"nope\"").unwrap();
        assert_eq!(t.primary, Color::Rgb(1, 2, 3));
        assert_eq!(t.error, Theme::default().error);
    }

    #[test]
    fn flat_keys_without_table_are_ignored() {
        let t = Theme::from_toml("primary = \"#010203\"").unwrap();
        assert_eq!(t.primary, Theme::default().primary);
    }

    #[test]
    fn bad_toml_is_an_error() {
        assert!(Theme::from_toml("primary = ").is_err());
    }

    #[test]
    fn noctalia_template_matches_schema() {
        let template = include_str!("../templates/noctalia/aeonix-theme.toml");

        // Every role must be present.
        for role in [
            "primary", "secondary", "background", "foreground", "muted", "success", "error",
            "warning", "active",
        ] {
            assert!(
                template.contains(&format!("\n{role} = ")),
                "template is missing `{role}`"
            );
        }

        // Fill each {{placeholder}} the way Noctalia would, then parse it.
        let mut rendered = String::new();
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            rendered.push_str(&rest[..start]);
            let end = rest[start..].find("}}").expect("unclosed placeholder") + start + 2;
            rendered.push_str("#123456");
            rest = &rest[end..];
        }
        rendered.push_str(rest);

        let theme = Theme::from_toml(&rendered).unwrap();
        assert_eq!(theme.primary, Color::Rgb(0x12, 0x34, 0x56));
        assert_eq!(theme.error, Color::Rgb(0x12, 0x34, 0x56));
        assert_eq!(theme.success, Color::Rgb(0xa6, 0xe3, 0xa1));
    }
}
