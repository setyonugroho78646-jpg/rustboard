use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Default button colour (RGB) for newly imported sounds.
pub const DEFAULT_COLOR: [u8; 3] = [108, 140, 255];

/// Palette offered in the sound editor.
pub const COLOR_PALETTE: [[u8; 3]; 12] = [
    [108, 140, 255], // blue
    [124, 92, 255],  // violet
    [214, 93, 177],  // magenta
    [239, 83, 80],   // red
    [255, 138, 76],  // orange
    [255, 193, 7],   // amber
    [154, 205, 50],  // lime
    [46, 184, 114],  // green
    [26, 188, 156],  // teal
    [0, 172, 193],   // cyan
    [144, 164, 174], // slate
    [236, 239, 241], // light
];

/// A keyboard shortcut stored in portable, serialisable form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    /// Physical key name from the supported key table, e.g. `"Digit1"`, `"KeyA"`, `"F5"`.
    pub key: String,
}

impl HotkeyBinding {
    /// Human readable label such as `Ctrl + Alt + 1`.
    pub fn label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.super_key {
            parts.push("Win".into());
        }
        parts.push(key_display_name(&self.key));
        parts.join(" + ")
    }
}

/// Short, friendly name for a key identifier from the key table.
pub fn key_display_name(key: &str) -> String {
    if let Some(rest) = key.strip_prefix("Digit") {
        return rest.to_string();
    }
    if let Some(rest) = key.strip_prefix("Key") {
        return rest.to_string();
    }
    if let Some(rest) = key.strip_prefix("Numpad") {
        return format!("Num {rest}");
    }
    match key {
        "ArrowUp" => "Up".into(),
        "ArrowDown" => "Down".into(),
        "ArrowLeft" => "Left".into(),
        "ArrowRight" => "Right".into(),
        "Space" => "Space".into(),
        "Escape" => "Esc".into(),
        "PageUp" => "PgUp".into(),
        "PageDown" => "PgDn".into(),
        "Backquote" => "`".into(),
        "Minus" => "-".into(),
        "Equal" => "=".into(),
        "BracketLeft" => "[".into(),
        "BracketRight" => "]".into(),
        "Backslash" => "\\".into(),
        "Semicolon" => ";".into(),
        "Quote" => "'".into(),
        "Comma" => ",".into(),
        "Period" => ".".into(),
        "Slash" => "/".into(),
        other => other.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub category_id: String,
    pub color: [u8; 3],
    pub volume: f32,
    pub looped: bool,
    pub favorite: bool,
    #[serde(default)]
    pub hotkey: Option<HotkeyBinding>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

impl Sound {
    /// Creates a new sound with conservative defaults.
    pub fn new(
        id: String,
        name: String,
        path: PathBuf,
        category_id: String,
        color: [u8; 3],
    ) -> Self {
        Self {
            id,
            name,
            path,
            category_id,
            color,
            volume: 1.0,
            looped: false,
            favorite: false,
            hotkey: None,
            duration_ms: None,
        }
    }

    /// Clamps persisted values so a hand-edited config cannot break playback.
    pub fn sanitize(&mut self) {
        self.volume = if self.volume.is_finite() {
            self.volume.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if self.name.trim().is_empty() {
            self.name = self
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Untitled".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_label_formats_modifiers_and_key() {
        let b = HotkeyBinding {
            ctrl: true,
            alt: true,
            shift: false,
            super_key: false,
            key: "Digit1".into(),
        };
        assert_eq!(b.label(), "Ctrl + Alt + 1");

        let b = HotkeyBinding {
            ctrl: false,
            alt: false,
            shift: true,
            super_key: false,
            key: "KeyA".into(),
        };
        assert_eq!(b.label(), "Shift + A");

        let b = HotkeyBinding {
            ctrl: false,
            alt: false,
            shift: false,
            super_key: false,
            key: "F5".into(),
        };
        assert_eq!(b.label(), "F5");
    }

    #[test]
    fn sanitize_clamps_volume_and_fixes_empty_name() {
        let mut s = Sound::new(
            "id".into(),
            "   ".into(),
            PathBuf::from(r"C:\audio\vine boom.wav"),
            "meme".into(),
            DEFAULT_COLOR,
        );
        s.volume = 7.5;
        s.sanitize();
        assert_eq!(s.volume, 1.0);
        assert_eq!(s.name, "vine boom");

        s.volume = f32::NAN;
        s.sanitize();
        assert_eq!(s.volume, 1.0);

        s.volume = -2.0;
        s.sanitize();
        assert_eq!(s.volume, 0.0);
    }
}
