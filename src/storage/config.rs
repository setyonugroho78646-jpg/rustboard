//! Versioned local JSON configuration with atomic writes and recovery.

use crate::error::{AppError, Result};
use crate::models::{default_categories, Category, Settings, Sound, FALLBACK_CATEGORY_ID};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CONFIG_VERSION: u32 = 1;
pub const CONFIG_FILE_NAME: &str = "config.json";

/// Everything RustBoard persists between sessions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    #[serde(default)]
    pub sounds: Vec<Sound>,
    #[serde(default = "default_categories")]
    pub categories: Vec<Category>,
    #[serde(default)]
    pub settings: Settings,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            sounds: Vec::new(),
            categories: default_categories(),
            settings: Settings::default(),
        }
    }
}

impl Config {
    /// Repairs values that could break playback or the UI if hand-edited.
    pub fn sanitize(&mut self) {
        self.version = CONFIG_VERSION;
        self.settings.sanitize();
        if self.categories.is_empty() {
            self.categories = default_categories();
        }
        if !self.categories.iter().any(|c| c.id == FALLBACK_CATEGORY_ID) {
            self.categories
                .push(Category::new(FALLBACK_CATEGORY_ID, "Custom"));
        }
        let known: Vec<String> = self.categories.iter().map(|c| c.id.clone()).collect();
        for s in &mut self.sounds {
            s.sanitize();
            if !known.contains(&s.category_id) {
                s.category_id = FALLBACK_CATEGORY_ID.to_string();
            }
        }
    }
}

/// Result of loading the configuration file at startup.
#[derive(Debug)]
pub enum LoadOutcome {
    /// File exists and was read successfully.
    Loaded(Config),
    /// No configuration file exists yet; defaults are used.
    Fresh(Config),
    /// The existing file was unreadable/damaged and was moved aside to `backup`;
    /// defaults are used and the app may keep saving.
    Recovered {
        config: Config,
        backup: PathBuf,
        message: String,
    },
    /// The existing file must not be touched (newer version or unreadable).
    /// The app runs with in-memory defaults and persistence is disabled.
    Blocked { config: Config, message: String },
}

/// Local configuration directory, e.g. `%APPDATA%\RustBoard\config` on Windows.
pub fn config_dir() -> Result<PathBuf> {
    ProjectDirs::from("", "", "RustBoard")
        .map(|p| p.config_dir().to_path_buf())
        .ok_or(AppError::ConfigDir)
}

pub fn config_path() -> Result<PathBuf> {
    Ok(config_dir()?.join(CONFIG_FILE_NAME))
}

/// Parses configuration text, checking the version first so newer files are never misread.
pub fn parse_config(text: &str, path: &Path) -> Result<Config> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|source| AppError::ConfigParse {
            path: path.to_path_buf(),
            source,
        })?;
    let version = value.get("version").and_then(|v| v.as_u64()).unwrap_or(1) as u32;
    if version > CONFIG_VERSION {
        return Err(AppError::ConfigTooNew {
            found: version,
            supported: CONFIG_VERSION,
        });
    }
    let mut config: Config =
        serde_json::from_value(value).map_err(|source| AppError::ConfigParse {
            path: path.to_path_buf(),
            source,
        })?;
    config.version = CONFIG_VERSION;
    config.sanitize();
    Ok(config)
}

/// Loads the configuration, recovering safely from missing or damaged files.
pub fn load_or_default(path: &Path) -> LoadOutcome {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return LoadOutcome::Fresh(Config::default());
        }
        Err(e) => {
            return LoadOutcome::Blocked {
                config: Config::default(),
                message: format!(
                    "Could not read configuration at {}: {e}. Existing file left untouched; changes will not be saved this session.",
                    path.display()
                ),
            };
        }
    };

    match parse_config(&text, path) {
        Ok(config) => LoadOutcome::Loaded(config),
        Err(AppError::ConfigTooNew { found, supported }) => LoadOutcome::Blocked {
            config: Config::default(),
            message: format!(
                "Configuration at {} was written by a newer RustBoard (version {found}, this build supports {supported}). It was left untouched and changes will not be saved this session.",
                path.display()
            ),
        },
        Err(err) => {
            let backup = damaged_backup_path(path);
            match fs::rename(path, &backup) {
                Ok(()) => {
                    let mut config = Config::default();
                    config.sanitize();
                    LoadOutcome::Recovered {
                        config,
                        backup: backup.clone(),
                        message: format!(
                            "{err}. The damaged file was kept as {} and a fresh configuration was created.",
                            backup.display()
                        ),
                    }
                }
                Err(rename_err) => LoadOutcome::Blocked {
                    config: Config::default(),
                    message: format!(
                        "{err}. It could not be moved aside ({rename_err}); the file was left untouched and changes will not be saved this session."
                    ),
                },
            }
        }
    }
}

fn damaged_backup_path(path: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("config");
    path.with_file_name(format!("{stem}.damaged-{stamp}.json"))
}

/// Writes the configuration atomically: temp file in the same folder, flushed, then renamed.
pub fn save(path: &Path, config: &Config) -> Result<()> {
    let write_err = |source: std::io::Error| AppError::ConfigWrite {
        path: path.to_path_buf(),
        source,
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(write_err)?;
    }
    let mut to_write = config.clone();
    to_write.version = CONFIG_VERSION;
    let json = serde_json::to_string_pretty(&to_write).map_err(|e| AppError::ConfigWrite {
        path: path.to_path_buf(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
    })?;

    let tmp = path.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp).map_err(write_err)?;
        file.write_all(json.as_bytes()).map_err(write_err)?;
        file.sync_all().map_err(write_err)?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(write_err(e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{HotkeyBinding, DEFAULT_COLOR};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "rustboard-test-{}-{}-{}",
            tag,
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_sound() -> Sound {
        let mut s = Sound::new(
            "snd-1".into(),
            "Vine Boom".into(),
            PathBuf::from(r"C:\audio\vine boom.wav"),
            "meme".into(),
            DEFAULT_COLOR,
        );
        s.favorite = true;
        s.volume = 0.65;
        s.looped = true;
        s.hotkey = Some(HotkeyBinding {
            ctrl: true,
            alt: true,
            shift: false,
            super_key: false,
            key: "Digit1".into(),
        });
        s
    }

    #[test]
    fn missing_file_yields_fresh_defaults() {
        let dir = temp_dir("missing");
        let path = dir.join("config.json");
        match load_or_default(&path) {
            LoadOutcome::Fresh(cfg) => {
                assert!(cfg.sounds.is_empty());
                assert_eq!(cfg.categories.len(), 6);
                assert!(cfg.categories.iter().any(|c| c.name == "Meme"));
            }
            other => panic!("expected Fresh, got {other:?}"),
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn roundtrip_preserves_every_field() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("config.json");
        let mut cfg = Config::default();
        cfg.sounds.push(sample_sound());
        cfg.settings.master_volume = 0.42;
        cfg.settings.max_playbacks = 8;
        cfg.settings.output_device = Some("Speakers".into());
        cfg.settings.hotkeys_enabled = false;
        cfg.settings.compact_grid = true;

        save(&path, &cfg).unwrap();
        assert!(!path.with_extension("json.tmp").exists());

        let loaded = match load_or_default(&path) {
            LoadOutcome::Loaded(c) => c,
            other => panic!("expected Loaded, got {other:?}"),
        };
        assert_eq!(loaded.sounds, cfg.sounds);
        assert_eq!(loaded.settings, cfg.settings);
        assert_eq!(loaded.categories, cfg.categories);
        assert_eq!(loaded.version, CONFIG_VERSION);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn damaged_json_is_backed_up_not_overwritten() {
        let dir = temp_dir("damaged");
        let path = dir.join("config.json");
        let garbage = "{ this is not json";
        fs::write(&path, garbage).unwrap();

        let backup = match load_or_default(&path) {
            LoadOutcome::Recovered {
                config,
                backup,
                message,
            } => {
                assert!(config.sounds.is_empty());
                assert!(message.contains("damaged"));
                backup
            }
            other => panic!("expected Recovered, got {other:?}"),
        };
        assert!(!path.exists(), "damaged file must be moved aside");
        assert_eq!(fs::read_to_string(&backup).unwrap(), garbage);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn newer_version_is_never_touched() {
        let dir = temp_dir("newer");
        let path = dir.join("config.json");
        let original = r#"{"version": 99, "sounds": []}"#;
        fs::write(&path, original).unwrap();

        match load_or_default(&path) {
            LoadOutcome::Blocked { message, .. } => assert!(message.contains("newer")),
            other => panic!("expected Blocked, got {other:?}"),
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_category_and_bad_values_are_repaired() {
        let dir = temp_dir("repair");
        let path = dir.join("config.json");
        let mut sound = sample_sound();
        sound.category_id = "ghost".into();
        sound.volume = 12.0;
        let json = format!(
            r#"{{"version":1,"settings":{{"max_playbacks":0,"master_volume":3.0}},"sounds":[{}]}}"#,
            serde_json::to_string(&sound).unwrap()
        );
        fs::write(&path, json).unwrap();

        let cfg = match load_or_default(&path) {
            LoadOutcome::Loaded(c) => c,
            other => panic!("expected Loaded, got {other:?}"),
        };
        assert_eq!(cfg.sounds[0].category_id, FALLBACK_CATEGORY_ID);
        assert_eq!(cfg.sounds[0].volume, 1.0);
        assert_eq!(cfg.settings.max_playbacks, 1);
        assert_eq!(cfg.settings.master_volume, 1.0);
        assert!(cfg.categories.iter().any(|c| c.id == FALLBACK_CATEGORY_ID));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn route_through_blocked_when_path_is_a_directory() {
        let dir = temp_dir("unreadable");
        let path = dir.join("config.json");
        fs::create_dir_all(&path).unwrap();
        match load_or_default(&path) {
            LoadOutcome::Blocked { .. } => {}
            other => panic!("expected Blocked, got {other:?}"),
        }
        let _ = fs::remove_dir_all(dir);
    }
}
