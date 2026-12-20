use serde::{Deserialize, Serialize};

pub const DEFAULT_MAX_PLAYBACKS: usize = 16;
pub const MIN_MAX_PLAYBACKS: usize = 1;
pub const MAX_MAX_PLAYBACKS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Midnight,
}

impl Theme {
    pub fn label(self) -> &'static str {
        match self {
            Theme::Dark => "Dark",
            Theme::Midnight => "Midnight",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    /// Master volume, 0.0..=1.0.
    pub master_volume: f32,
    /// Maximum number of simultaneous playback instances.
    pub max_playbacks: usize,
    /// Output device name; `None` means the system default device.
    pub output_device: Option<String>,
    /// Chosen microphone; capturing it is off until `mic_passthrough` is switched on.
    pub input_device: Option<String>,
    /// Manual monitoring/passthrough switch: mix the chosen microphone into the output.
    /// Off by default so selecting a microphone never plays it back unexpectedly.
    pub mic_passthrough: bool,
    pub hotkeys_enabled: bool,
    pub confirm_remove: bool,
    /// Compact sound cards instead of the regular size.
    pub compact_grid: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            master_volume: 0.8,
            max_playbacks: DEFAULT_MAX_PLAYBACKS,
            output_device: None,
            input_device: None,
            mic_passthrough: false,
            hotkeys_enabled: true,
            confirm_remove: true,
            compact_grid: false,
        }
    }
}

impl Settings {
    /// Clamps values that a hand-edited configuration could put out of range.
    pub fn sanitize(&mut self) {
        if !self.master_volume.is_finite() {
            self.master_volume = 0.8;
        }
        self.master_volume = self.master_volume.clamp(0.0, 1.0);
        self.max_playbacks = self
            .max_playbacks
            .clamp(MIN_MAX_PLAYBACKS, MAX_MAX_PLAYBACKS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_conservative() {
        let s = Settings::default();
        assert_eq!(s.max_playbacks, 16);
        assert!(s.master_volume > 0.0 && s.master_volume <= 1.0);
        assert!(s.hotkeys_enabled);
        assert!(s.output_device.is_none());
        assert!(s.input_device.is_none());
        assert!(!s.mic_passthrough, "microphone monitoring must be opt-in");
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut s = Settings {
            master_volume: 9.0,
            max_playbacks: 0,
            ..Default::default()
        };
        s.sanitize();
        assert_eq!(s.master_volume, 1.0);
        assert_eq!(s.max_playbacks, MIN_MAX_PLAYBACKS);

        s.master_volume = f32::NAN;
        s.max_playbacks = 10_000;
        s.sanitize();
        assert_eq!(s.master_volume, 0.8);
        assert_eq!(s.max_playbacks, MAX_MAX_PLAYBACKS);
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let s: Settings = serde_json::from_str(r#"{"master_volume":0.5}"#).unwrap();
        assert_eq!(s.master_volume, 0.5);
        assert_eq!(s.max_playbacks, DEFAULT_MAX_PLAYBACKS);
        assert_eq!(s.theme, Theme::Dark);
        // Configs written before microphone passthrough existed load with it off.
        assert!(s.input_device.is_none());
        assert!(!s.mic_passthrough);
    }

    #[test]
    fn old_config_with_selected_microphone_does_not_start_monitoring() {
        let s: Settings = serde_json::from_str(r#"{"input_device":"Microphone (YU7)"}"#).unwrap();
        assert_eq!(s.input_device.as_deref(), Some("Microphone (YU7)"));
        assert!(!s.mic_passthrough);
    }
}
