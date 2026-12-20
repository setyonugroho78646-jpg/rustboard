//! Application state and the eframe update loop.
//!
//! The UI thread owns the model, the hotkey manager and the audio engine handle. All audio work
//! happens on the engine worker thread; the UI only exchanges typed commands and events.

use crate::audio::{device, probe_duration, AudioEngine, Command, EngineEvent, InstanceId};
use crate::hotkeys::Hotkeys;
use crate::models::sound::COLOR_PALETTE;
use crate::models::{Category, HotkeyBinding, Settings, Sound, Theme, FALLBACK_CATEGORY_ID};
use crate::storage::{self, Config, LoadOutcome};
use crate::ui::{self, Filter, Page};
use crate::utils;
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

const SAVE_DEBOUNCE: Duration = Duration::from_millis(350);
const TOAST_INFO: Duration = Duration::from_secs(3);
const TOAST_ERROR: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub kind: ToastKind,
    pub text: String,
    pub expires: Instant,
}

#[derive(Debug, Clone)]
pub enum ProbeTarget {
    Sound(String),
    Editor,
}

pub struct ProbeResult {
    pub target: ProbeTarget,
    pub duration_ms: Option<u64>,
}

/// Working copy edited by the Edit Sound window; applied only when the user saves.
#[derive(Debug, Clone)]
pub struct EditorState {
    pub sound_id: String,
    pub name: String,
    pub path_text: String,
    pub category_id: String,
    pub color: [u8; 3],
    pub volume: f32,
    pub looped: bool,
    pub favorite: bool,
    pub hotkey: Option<HotkeyBinding>,
    pub duration_ms: Option<u64>,
    pub capturing: bool,
    pub error: Option<String>,
}

pub struct RustBoardApp {
    pub config: Config,
    pub config_path: PathBuf,
    /// Set when the config file must not be written this session (newer version, unreadable).
    pub persistence_blocked: Option<String>,

    pub(crate) engine: AudioEngine,
    hotkeys: Hotkeys,

    pub page: Page,
    pub filter: Filter,
    pub search: String,

    /// Playing instances: instance id -> sound id.
    pub active: HashMap<InstanceId, String>,
    pub paused: bool,

    pub editor: Option<EditorState>,
    pub confirm_remove: Option<String>,
    pub confirm_reset: bool,
    pub new_category_name: String,

    pub outputs: Vec<String>,
    pub inputs: Vec<String>,
    pub device_current: Option<String>,
    pub device_note: Option<String>,
    /// Active microphone passthrough device; `None` when passthrough is off.
    pub input_current: Option<String>,
    pub input_note: Option<String>,
    /// Peak microphone level reported by the engine (0.0..=1.0).
    pub input_level: f32,

    pub toasts: Vec<Toast>,
    pub(crate) missing_files: HashSet<String>,

    pub(crate) drag: Option<(String, usize)>,
    pub(crate) drop_target: Option<usize>,

    pub(crate) probe_tx: Sender<ProbeResult>,
    probe_rx: Receiver<ProbeResult>,
    probes_pending: usize,

    dirty: bool,
    last_change: Instant,
    was_focused: bool,
}

impl RustBoardApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (config_path, outcome) = match storage::config_path() {
            Ok(path) => {
                let outcome = storage::load_or_default(&path);
                (path, outcome)
            }
            Err(error) => (
                PathBuf::new(),
                LoadOutcome::Blocked {
                    config: Config::default(),
                    message: error.to_string(),
                },
            ),
        };

        let mut startup_toasts: Vec<(ToastKind, String)> = Vec::new();
        let (config, persistence_blocked, initial_dirty) = match outcome {
            LoadOutcome::Loaded(config) => (config, None, false),
            // First launch: write the default configuration so the file exists from the start.
            LoadOutcome::Fresh(config) => (config, None, true),
            LoadOutcome::Recovered {
                config, message, ..
            } => {
                startup_toasts.push((ToastKind::Error, message));
                (config, None, true)
            }
            LoadOutcome::Blocked { config, message } => {
                startup_toasts.push((ToastKind::Error, message.clone()));
                (config, Some(message), false)
            }
        };
        let mut config = config;
        config.sanitize();

        ui::apply_theme(&cc.egui_ctx, config.settings.theme);

        let engine = AudioEngine::spawn(
            config.settings.master_volume,
            config.settings.max_playbacks,
            config.settings.output_device.clone(),
            config.settings.input_device.clone(),
            config.settings.mic_passthrough,
        );
        let mut hotkeys = Hotkeys::new(engine.sender());
        hotkeys.attach_repaint(&cc.egui_ctx);
        hotkeys.sync(&config.sounds, config.settings.hotkeys_enabled);

        let missing_files: HashSet<String> = config
            .sounds
            .iter()
            .filter(|s| !s.path.exists())
            .map(|s| s.id.clone())
            .collect();
        let (probe_tx, probe_rx) = mpsc::channel();

        let mut app = Self {
            config,
            config_path,
            persistence_blocked,
            engine,
            hotkeys,
            page: Page::Soundboard,
            filter: Filter::All,
            search: String::new(),
            active: HashMap::new(),
            paused: false,
            editor: None,
            confirm_remove: None,
            confirm_reset: false,
            new_category_name: String::new(),
            outputs: Vec::new(),
            inputs: Vec::new(),
            device_current: None,
            device_note: None,
            input_current: None,
            input_note: None,
            input_level: 0.0,
            toasts: Vec::new(),
            missing_files,
            drag: None,
            drop_target: None,
            probe_tx,
            probe_rx,
            probes_pending: 0,
            dirty: initial_dirty,
            last_change: Instant::now(),
            was_focused: true,
        };
        // Ask the worker for the device list; the answer arrives as an engine event.
        app.engine.send(Command::EnumerateDevices);
        for (kind, text) in startup_toasts {
            app.toast(kind, text);
        }
        app
    }

    // ------------------------------------------------------------------ helpers

    pub fn palette(&self) -> ui::Palette {
        ui::palette(self.config.settings.theme)
    }

    pub fn category_name(&self, id: &str) -> String {
        self.config
            .categories
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "Uncategorized".to_string())
    }

    pub fn filter_title(&self) -> String {
        match &self.filter {
            Filter::All => "All Sounds".to_string(),
            Filter::Favorites => "Favorites".to_string(),
            Filter::Category(id) => self.category_name(id),
        }
    }

    /// Indices into `config.sounds` that pass the current filter and search query.
    pub fn filtered_indices(&self) -> Vec<usize> {
        let query = self.search.trim().to_lowercase();
        self.config
            .sounds
            .iter()
            .enumerate()
            .filter(|(_, sound)| {
                let passes_filter = match &self.filter {
                    Filter::All => true,
                    Filter::Favorites => sound.favorite,
                    Filter::Category(id) => &sound.category_id == id,
                };
                passes_filter && (query.is_empty() || sound.name.to_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn active_summary(&self) -> String {
        let mut counts: Vec<(&str, usize)> = Vec::new();
        for sound_id in self.active.values() {
            if let Some(entry) = counts.iter_mut().find(|(id, _)| *id == sound_id.as_str()) {
                entry.1 += 1;
            } else {
                let name = self
                    .config
                    .sounds
                    .iter()
                    .find(|s| &s.id == sound_id)
                    .map(|s| s.name.as_str())
                    .unwrap_or("Unknown");
                counts.push((name, 1));
            }
        }
        let shown: Vec<String> = counts
            .iter()
            .take(2)
            .map(|(name, n)| {
                if *n > 1 {
                    format!("{name} x{n}")
                } else {
                    (*name).to_string()
                }
            })
            .collect();
        let extra = counts.len().saturating_sub(2);
        if extra > 0 {
            format!("{}, +{extra} more", shown.join(", "))
        } else {
            shown.join(", ")
        }
    }

    pub fn registered_hotkeys(&self) -> usize {
        self.hotkeys.registered_count()
    }

    pub fn hotkey_failures(&self) -> &HashMap<String, String> {
        self.hotkeys.failures()
    }

    pub fn hotkey_backend_error(&self) -> Option<&str> {
        self.hotkeys.backend_error()
    }

    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.last_change = Instant::now();
    }

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        let lifetime = match kind {
            ToastKind::Error => TOAST_ERROR,
            _ => TOAST_INFO,
        };
        self.toasts.push(Toast {
            kind,
            text: text.into(),
            expires: Instant::now() + lifetime,
        });
        // Keep the overlay small even during bursts (e.g. many missing files).
        if self.toasts.len() > 4 {
            let overflow = self.toasts.len() - 4;
            self.toasts.drain(..overflow);
        }
    }

    pub fn toast_success(&mut self, text: &str) {
        self.toast(ToastKind::Success, text);
    }

    /// Writes the config now (atomic replace). Never overwrites when persistence is blocked.
    pub fn save_now(&mut self) {
        if self.persistence_blocked.is_some() {
            self.dirty = false;
            return;
        }
        match storage::save(&self.config_path, &self.config) {
            Ok(()) => self.dirty = false,
            Err(error) => {
                self.dirty = false;
                let message = format!(
                    "{error}. Changes are kept in memory, but could not be written to disk; further changes will not be saved until RustBoard is restarted."
                );
                self.persistence_blocked = Some(message.clone());
                self.toast(ToastKind::Error, message);
            }
        }
    }

    fn sync_hotkeys(&mut self) {
        self.hotkeys
            .sync(&self.config.sounds, self.config.settings.hotkeys_enabled);
    }

    fn refresh_missing_files(&mut self) {
        self.missing_files = self
            .config
            .sounds
            .iter()
            .filter(|s| !s.path.exists())
            .map(|s| s.id.clone())
            .collect();
    }

    fn spawn_probe(&mut self, target: ProbeTarget, path: PathBuf) {
        let tx = self.probe_tx.clone();
        self.probes_pending += 1;
        let spawned = std::thread::Builder::new()
            .name("rustboard-probe".into())
            .spawn(move || {
                let duration_ms = probe_duration(&path);
                let _ = tx.send(ProbeResult {
                    target,
                    duration_ms,
                });
            });
        if spawned.is_err() {
            // Probe is best effort: duration simply stays unknown.
            self.probes_pending = self.probes_pending.saturating_sub(1);
        }
    }

    // ------------------------------------------------------------------ playback

    pub fn play_sound(&mut self, sound_id: &str) {
        let Some(sound) = self.config.sounds.iter().find(|s| s.id == sound_id) else {
            return;
        };
        if !sound.path.exists() {
            self.missing_files.insert(sound.id.clone());
            let name = sound.name.clone();
            self.toast(
                ToastKind::Error,
                format!(
                    "File not found for '{name}'. The sound was kept; right-click it and choose Edit... to relink the file."
                ),
            );
            return;
        }
        self.missing_files.remove(sound_id);
        self.engine.send(Command::Play {
            sound_id: sound.id.clone(),
            path: sound.path.clone(),
            volume: sound.volume,
            looped: sound.looped,
        });
    }

    pub fn stop_sound(&mut self, sound_id: &str) {
        self.engine.send(Command::StopSound {
            sound_id: sound_id.to_string(),
        });
    }

    pub fn stop_all(&mut self) {
        self.engine.send(Command::StopAll);
    }

    pub fn toggle_pause(&mut self) {
        if self.active.is_empty() {
            return;
        }
        self.engine.send(Command::SetPaused {
            paused: !self.paused,
        });
    }

    pub fn set_master_volume(&mut self, volume: f32) {
        let volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.config.settings.master_volume = volume;
        self.engine.send(Command::SetMasterVolume { volume });
        self.mark_dirty();
    }

    pub fn set_max_playbacks(&mut self, limit: usize) {
        let limit = limit.clamp(
            crate::models::settings::MIN_MAX_PLAYBACKS,
            crate::models::settings::MAX_MAX_PLAYBACKS,
        );
        self.config.settings.max_playbacks = limit;
        self.engine.send(Command::SetLimit { limit });
        self.mark_dirty();
    }

    // ------------------------------------------------------------------ devices

    pub fn select_device(&mut self, name: Option<String>) {
        self.config.settings.output_device = name.clone();
        self.engine.send(Command::SwitchDevice { name });
        self.mark_dirty();
    }

    /// Chooses the microphone. Monitoring/passthrough stays off until `set_mic_passthrough(true)`
    /// is called explicitly; choosing a device never plays it back by itself.
    pub fn select_input_device(&mut self, name: Option<String>) {
        self.config.settings.input_device = name.clone();
        if name.is_none() {
            self.config.settings.mic_passthrough = false;
        }
        let passthrough = self.config.settings.mic_passthrough;
        self.input_note = None;
        self.engine
            .send(Command::SetInputDevice { name, passthrough });
        self.mark_dirty();
    }

    /// Manual monitoring/passthrough switch.
    pub fn set_mic_passthrough(&mut self, enabled: bool) {
        let enabled = enabled && self.config.settings.input_device.is_some();
        self.config.settings.mic_passthrough = enabled;
        self.input_note = None;
        self.engine.send(Command::SetInputDevice {
            name: self.config.settings.input_device.clone(),
            passthrough: enabled,
        });
        self.mark_dirty();
    }

    /// One-click "use as microphone in any app": routes soundboard output into an installed
    /// virtual audio device and, when no real microphone is selected yet, picks one. Monitoring
    /// itself stays manual. Never falls back silently when no virtual device is installed.
    pub fn setup_virtual_output(&mut self) {
        let Some(virtual_out) = device::preferred_virtual_output(&self.outputs) else {
            self.toast(
                ToastKind::Error,
                "No virtual audio device (RustBoard Virtual Output / Voicemeeter / VB-CABLE) is installed. Run the RustBoard Setup installer, restart Windows, click Refresh, then Set up again.",
            );
            return;
        };
        if self.config.settings.output_device.as_deref() != Some(virtual_out.as_str()) {
            self.select_device(Some(virtual_out.clone()));
        }
        let real_mic_selected = self
            .config
            .settings
            .input_device
            .as_deref()
            .is_some_and(|name| !device::is_virtual_mic(name));
        if !real_mic_selected {
            if let Some(mic) = device::preferred_physical_input(&self.inputs) {
                self.select_input_device(Some(mic));
            }
        }
        let message = match device::virtual_mic_for(&virtual_out, &self.inputs) {
            Some(mic) => format!(
                "Routed to '{virtual_out}'. In any app (Discord, Roblox, OBS, Zoom, games...) choose '{mic}' as the microphone. Tick 'Monitor microphone' to send your mic too."
            ),
            None => format!(
                "Routed to '{virtual_out}', but its recording endpoint is not enabled. Enable it under Windows Sound settings > Recording."
            ),
        };
        self.toast(ToastKind::Success, message);
    }

    // ------------------------------------------------------------------ settings

    pub fn set_theme(&mut self, ctx: &egui::Context, theme: Theme) {
        self.config.settings.theme = theme;
        ui::apply_theme(ctx, theme);
        self.mark_dirty();
    }

    pub fn set_hotkeys_enabled(&mut self, enabled: bool) {
        self.config.settings.hotkeys_enabled = enabled;
        self.sync_hotkeys();
        self.mark_dirty();
        if enabled {
            let failed = self.hotkeys.failures().len();
            if failed > 0 {
                self.toast(
                    ToastKind::Error,
                    format!(
                        "{failed} shortcut(s) could not be registered. See Settings > Hotkeys for details."
                    ),
                );
            } else {
                self.toast_success("Global hotkeys enabled.");
            }
        } else {
            self.toast(ToastKind::Info, "Global hotkeys disabled.");
        }
    }

    pub fn reset_settings(&mut self, ctx: &egui::Context) {
        self.config.settings = Settings::default();
        ui::apply_theme(ctx, self.config.settings.theme);
        let settings = self.config.settings.clone();
        self.engine.send(Command::SetMasterVolume {
            volume: settings.master_volume,
        });
        self.engine.send(Command::SetLimit {
            limit: settings.max_playbacks,
        });
        self.engine.send(Command::SwitchDevice {
            name: settings.output_device.clone(),
        });
        self.engine.send(Command::SetInputDevice {
            name: settings.input_device.clone(),
            passthrough: settings.mic_passthrough,
        });
        self.sync_hotkeys();
        self.confirm_reset = false;
        self.mark_dirty();
        self.toast_success("Settings reset to defaults.");
    }

    pub fn open_config_folder(&mut self) {
        if let Some(dir) = self.config_path.parent() {
            if dir.as_os_str().is_empty() {
                return;
            }
            let _ = std::process::Command::new("explorer").arg(dir).spawn();
        }
    }

    // ------------------------------------------------------------------ sounds

    pub fn add_sounds_dialog(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .set_title("Add sounds")
            .add_filter(
                format!("Audio files ({})", utils::SUPPORTED_FORMATS_LABEL),
                &utils::SUPPORTED_EXTENSIONS,
            )
            .add_filter("All files", &["*"])
            .pick_files()
        else {
            return;
        };

        let mut default_category = match &self.filter {
            Filter::Category(id) => id.clone(),
            _ => FALLBACK_CATEGORY_ID.to_string(),
        };
        if !self
            .config
            .categories
            .iter()
            .any(|c| c.id == default_category)
        {
            default_category = FALLBACK_CATEGORY_ID.to_string();
        }

        let mut added = 0usize;
        for path in paths {
            let file_name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            if !utils::is_supported_audio(&path) {
                self.toast(
                    ToastKind::Error,
                    format!(
                        "Skipped '{file_name}': unsupported format. Supported formats: {}.",
                        utils::SUPPORTED_FORMATS_LABEL
                    ),
                );
                continue;
            }
            if let Some(existing) = self
                .config
                .sounds
                .iter()
                .find(|s| utils::same_path(&s.path, &path))
            {
                self.toast(
                    ToastKind::Info,
                    format!(
                        "'{file_name}' is already in the soundboard as '{}' and was skipped.",
                        existing.name
                    ),
                );
                continue;
            }
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "Untitled".to_string());
            let color = COLOR_PALETTE[(self.config.sounds.len() + added) % COLOR_PALETTE.len()];
            let id = utils::new_id("snd");
            let sound = Sound::new(
                id.clone(),
                name,
                path.clone(),
                default_category.clone(),
                color,
            );
            self.spawn_probe(ProbeTarget::Sound(id), path);
            self.config.sounds.push(sound);
            added += 1;
        }

        if added > 0 {
            self.sync_hotkeys();
            self.mark_dirty();
            self.toast(
                ToastKind::Success,
                format!("Added {added} sound{}.", if added == 1 { "" } else { "s" }),
            );
        }
    }

    pub fn open_editor(&mut self, sound_id: &str) {
        let Some(sound) = self.config.sounds.iter().find(|s| s.id == sound_id) else {
            return;
        };
        self.editor = Some(EditorState {
            sound_id: sound.id.clone(),
            name: sound.name.clone(),
            path_text: sound.path.display().to_string(),
            category_id: sound.category_id.clone(),
            color: sound.color,
            volume: sound.volume,
            looped: sound.looped,
            favorite: sound.favorite,
            hotkey: sound.hotkey.clone(),
            duration_ms: sound.duration_ms,
            capturing: false,
            error: None,
        });
    }

    /// Validates and applies the Edit Sound window. Keeps the window open on validation errors.
    pub fn apply_editor(&mut self) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let name = editor.name.trim().to_string();
        let path_text = editor.path_text.trim().to_string();
        let validation_error = if name.is_empty() {
            Some("Name cannot be empty.".to_string())
        } else if path_text.is_empty() {
            Some("Audio file path cannot be empty. Use Browse... to choose a file.".to_string())
        } else if !utils::is_supported_audio(&PathBuf::from(&path_text)) {
            Some(format!(
                "Unsupported audio format. Supported formats: {}.",
                utils::SUPPORTED_FORMATS_LABEL
            ))
        } else {
            None
        };
        if let Some(message) = validation_error {
            if let Some(editor) = self.editor.as_mut() {
                editor.error = Some(message);
            }
            return;
        }

        let Some(editor) = self.editor.take() else {
            return;
        };
        let new_path = PathBuf::from(path_text);
        let category_ok = self
            .config
            .categories
            .iter()
            .any(|c| c.id == editor.category_id);
        let Some(sound) = self
            .config
            .sounds
            .iter_mut()
            .find(|s| s.id == editor.sound_id)
        else {
            return;
        };
        let old_path = sound.path.clone();
        let old_volume = sound.volume;
        sound.name = name;
        sound.path = new_path.clone();
        sound.category_id = if category_ok {
            editor.category_id
        } else {
            FALLBACK_CATEGORY_ID.to_string()
        };
        sound.color = editor.color;
        sound.volume = editor.volume.clamp(0.0, 1.0);
        sound.looped = editor.looped;
        sound.favorite = editor.favorite;
        sound.hotkey = editor.hotkey;
        sound.duration_ms = editor.duration_ms;
        let sound_id = sound.id.clone();
        let sound_name = sound.name.clone();
        let new_volume = sound.volume;

        if (old_volume - new_volume).abs() > f32::EPSILON {
            self.engine.send(Command::SetSoundVolume {
                sound_id: sound_id.clone(),
                volume: new_volume,
            });
        }
        if old_path != new_path {
            if new_path.exists() {
                self.missing_files.remove(&sound_id);
            } else {
                self.missing_files.insert(sound_id.clone());
            }
        }
        if editor.duration_ms.is_none() {
            self.spawn_probe(ProbeTarget::Sound(sound_id.clone()), new_path);
        }

        self.sync_hotkeys();
        if let Some(failure) = self.hotkeys.failures().get(&sound_id).cloned() {
            self.toast(ToastKind::Error, failure);
        }
        self.mark_dirty();
        self.toast_success(&format!("Saved '{sound_name}'."));
    }

    pub fn toggle_favorite(&mut self, idx: usize) {
        if let Some(sound) = self.config.sounds.get_mut(idx) {
            sound.favorite = !sound.favorite;
            self.mark_dirty();
        }
    }

    pub fn toggle_loop(&mut self, idx: usize) {
        let Some(sound) = self.config.sounds.get_mut(idx) else {
            return;
        };
        sound.looped = !sound.looped;
        self.sync_hotkeys();
        self.mark_dirty();
    }

    pub fn toggle_grid_density(&mut self) {
        self.config.settings.compact_grid = !self.config.settings.compact_grid;
        self.mark_dirty();
    }

    /// Moves a sound to another position in the full list (drag & drop or Move earlier/later).
    pub fn reorder_sound(&mut self, from: usize, to: usize) {
        if from == to || from >= self.config.sounds.len() || to >= self.config.sounds.len() {
            return;
        }
        let sound = self.config.sounds.remove(from);
        self.config.sounds.insert(to, sound);
        self.mark_dirty();
    }

    pub fn request_remove(&mut self, sound_id: &str) {
        if self.config.settings.confirm_remove {
            self.confirm_remove = Some(sound_id.to_string());
        } else {
            self.remove_sound(sound_id);
        }
    }

    /// Removes only the RustBoard entry; the audio file on disk is never touched.
    pub fn remove_sound(&mut self, sound_id: &str) {
        self.engine.send(Command::StopSound {
            sound_id: sound_id.to_string(),
        });
        let Some(pos) = self.config.sounds.iter().position(|s| s.id == sound_id) else {
            return;
        };
        let removed = self.config.sounds.remove(pos);
        self.missing_files.remove(&removed.id);
        if self
            .editor
            .as_ref()
            .map(|e| e.sound_id == removed.id)
            .unwrap_or(false)
        {
            self.editor = None;
        }
        self.sync_hotkeys();
        self.mark_dirty();
        self.toast(
            ToastKind::Info,
            format!(
                "Removed '{}' from RustBoard. The audio file on disk was not deleted.",
                removed.name
            ),
        );
    }

    // ------------------------------------------------------------------ categories

    pub fn add_category(&mut self) {
        let name = self.new_category_name.trim().to_string();
        if name.is_empty() {
            self.toast(ToastKind::Error, "Enter a category name first.");
            return;
        }
        if self
            .config
            .categories
            .iter()
            .any(|c| c.name.to_lowercase() == name.to_lowercase())
        {
            self.toast(
                ToastKind::Error,
                format!("A category named '{name}' already exists."),
            );
            return;
        }
        let id = utils::new_id("cat");
        self.config.categories.push(Category::new(id, name.clone()));
        self.new_category_name.clear();
        self.mark_dirty();
        self.toast_success(&format!("Category '{name}' added."));
    }

    pub fn delete_category(&mut self, id: &str) {
        if id == FALLBACK_CATEGORY_ID {
            self.toast(
                ToastKind::Error,
                "The Custom category is the fallback category and cannot be removed.",
            );
            return;
        }
        if self.config.categories.len() <= 1 {
            self.toast(ToastKind::Error, "At least one category is required.");
            return;
        }
        let Some(pos) = self.config.categories.iter().position(|c| c.id == id) else {
            return;
        };
        let removed = self.config.categories.remove(pos);
        let mut moved = 0usize;
        for sound in &mut self.config.sounds {
            if sound.category_id == removed.id {
                sound.category_id = FALLBACK_CATEGORY_ID.to_string();
                moved += 1;
            }
        }
        if let Filter::Category(filter_id) = &self.filter {
            if filter_id == id {
                self.filter = Filter::All;
            }
        }
        self.mark_dirty();
        if moved > 0 {
            self.toast(
                ToastKind::Info,
                format!(
                    "Category '{}' removed. {moved} sound(s) moved to Custom.",
                    removed.name
                ),
            );
        } else {
            self.toast(
                ToastKind::Info,
                format!("Category '{}' removed.", removed.name),
            );
        }
    }

    // ------------------------------------------------------------------ events

    fn drain_engine_events(&mut self) {
        for event in self.engine.poll_events() {
            match event {
                EngineEvent::Started { instance, sound_id } => {
                    self.active.insert(instance, sound_id);
                }
                EngineEvent::Ended { instance, .. } => {
                    self.active.remove(&instance);
                    if self.active.is_empty() {
                        self.paused = false;
                    }
                }
                EngineEvent::LimitReached { limit } => {
                    self.toast(
                        ToastKind::Error,
                        format!(
                            "Playback limit reached ({limit} sounds at once). Stop a sound, or raise the limit in Settings > Audio."
                        ),
                    );
                }
                EngineEvent::PlayFailed { sound_id, message } => {
                    self.toast(ToastKind::Error, message);
                    if let Some(sound) = self.config.sounds.iter().find(|s| s.id == sound_id) {
                        if !sound.path.exists() {
                            self.missing_files.insert(sound_id);
                        }
                    }
                }
                EngineEvent::Paused(paused) => {
                    self.paused = paused;
                }
                EngineEvent::Devices {
                    outputs,
                    inputs,
                    current_output,
                    current_input,
                } => {
                    self.outputs = outputs;
                    self.inputs = inputs;
                    self.device_current = current_output;
                    self.input_current = current_input;
                }
                EngineEvent::DeviceChanged { name, note } => {
                    self.device_current = Some(name);
                    match note {
                        Some(text) => {
                            self.device_note = Some(text.clone());
                            self.toast(ToastKind::Error, text);
                        }
                        None => self.device_note = None,
                    }
                }
                EngineEvent::InputChanged { name, note } => {
                    if name.is_none() {
                        self.input_level = 0.0;
                        // The engine switched monitoring off (missing/failed/disconnected mic):
                        // mirror that in the config and keep the microphone choice.
                        if let Some(text) = &note {
                            if self.config.settings.mic_passthrough {
                                self.config.settings.mic_passthrough = false;
                                self.mark_dirty();
                            }
                            self.toast(ToastKind::Error, text.clone());
                        }
                    }
                    self.input_current = name;
                    self.input_note = note;
                }
                EngineEvent::InputLevel(level) => {
                    // Each report is the peak since the previous one, so replace (don't accumulate).
                    self.input_level = level.clamp(0.0, 1.0);
                }
                EngineEvent::Notice(message) => {
                    self.toast(ToastKind::Error, message);
                }
            }
        }
    }

    fn drain_probe_results(&mut self) {
        while let Ok(result) = self.probe_rx.try_recv() {
            self.probes_pending = self.probes_pending.saturating_sub(1);
            match result.target {
                ProbeTarget::Sound(id) => {
                    let mut changed = false;
                    if let Some(sound) = self.config.sounds.iter_mut().find(|s| s.id == id) {
                        if sound.duration_ms != result.duration_ms {
                            sound.duration_ms = result.duration_ms;
                            changed = true;
                        }
                    }
                    if changed {
                        self.mark_dirty();
                    }
                }
                ProbeTarget::Editor => {
                    if let Some(editor) = self.editor.as_mut() {
                        editor.duration_ms = result.duration_ms;
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------ overlays

    fn show_confirm_remove(&mut self, ctx: &egui::Context) {
        let Some(sound_id) = self.confirm_remove.clone() else {
            return;
        };
        let p = self.palette();
        let name = self
            .config
            .sounds
            .iter()
            .find(|s| s.id == sound_id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "this sound".to_string());
        let mut remove = false;
        let mut cancel = false;
        egui::Window::new("Remove sound?")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(
                    egui::RichText::new(format!("Remove '{name}' from RustBoard?"))
                        .strong()
                        .size(14.5)
                        .color(p.text),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "The audio file on your disk will NOT be deleted. You can add it again later.",
                    )
                    .size(13.0)
                    .color(p.muted),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Remove from RustBoard")
                                    .color(egui::Color32::WHITE)
                                    .strong(),
                            )
                            .fill(p.danger)
                            .corner_radius(8)
                            .min_size(egui::vec2(0.0, 32.0)),
                        )
                        .clicked()
                    {
                        remove = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Cancel").color(p.text))
                                .fill(p.card)
                                .stroke(egui::Stroke::new(1.0_f32, p.border))
                                .corner_radius(8)
                                .min_size(egui::vec2(0.0, 32.0)),
                        )
                        .clicked()
                    {
                        cancel = true;
                    }
                });
            });
        if remove {
            self.confirm_remove = None;
            self.remove_sound(&sound_id);
        } else if cancel {
            self.confirm_remove = None;
        }
    }

    fn show_toasts(&mut self, ctx: &egui::Context) {
        if self.toasts.is_empty() {
            return;
        }
        let p = self.palette();
        egui::Area::new(egui::Id::new("rb-toasts"))
            .anchor(egui::Align2::RIGHT_TOP, [-16.0, 14.0])
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                for toast in &self.toasts {
                    let border = match toast.kind {
                        ToastKind::Info => p.accent,
                        ToastKind::Success => p.success,
                        ToastKind::Error => p.danger,
                    };
                    egui::Frame::new()
                        .fill(p.panel)
                        .stroke(egui::Stroke::new(1.2_f32, border))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(egui::Margin::symmetric(14, 11))
                        .show(ui, |ui| {
                            ui.set_max_width(360.0);
                            ui.label(egui::RichText::new(&toast.text).size(13.0).color(p.text));
                        });
                    ui.add_space(6.0);
                }
            });
    }
}

impl eframe::App for RustBoardApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_engine_events();
        self.drain_probe_results();

        // Re-check files and devices whenever the window regains focus (e.g. after plugging a drive).
        let focused = ctx.input(|i| i.focused);
        if focused && !self.was_focused {
            self.refresh_missing_files();
            self.engine.send(Command::EnumerateDevices);
        }
        self.was_focused = focused;

        // Expire toasts.
        let now = Instant::now();
        self.toasts.retain(|toast| toast.expires > now);

        // Flush pending writes when the user closes the window.
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty {
            self.save_now();
        }

        ui::sidebar::show(self, ctx);
        ui::controls::show(self, ctx);
        let p = self.palette();
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(p.bg)
                    .inner_margin(egui::Margin::symmetric(20, 18)),
            )
            .show(ctx, |ui| match self.page {
                Page::Soundboard => ui::soundboard::show(self, ui),
                Page::Categories => ui::categories::show(self, ui),
                Page::Settings => ui::settings::show(self, ui),
                Page::About => ui::settings::show_about(self, ui),
            });

        ui::sound_editor::show(self, ctx);
        self.show_confirm_remove(ctx);
        self.show_toasts(ctx);

        // Debounced save.
        if self.dirty {
            if self.last_change.elapsed() >= SAVE_DEBOUNCE {
                self.save_now();
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        // Wake up only when something needs progress updates.
        let mut wake: Option<Duration> = None;
        let mut consider = |d: Duration| {
            wake = Some(match wake {
                Some(current) if current < d => current,
                _ => d,
            });
        };
        if !self.active.is_empty() {
            consider(Duration::from_millis(100));
        }
        if self.input_current.is_some() {
            // Drains microphone level events so the meter (and fault notices) stay current.
            consider(Duration::from_millis(100));
        }
        if !self.toasts.is_empty() {
            consider(Duration::from_millis(300));
        }
        if self.probes_pending > 0 {
            consider(Duration::from_millis(150));
        }
        if self.editor.is_some() {
            consider(Duration::from_millis(300));
        }
        if let Some(delay) = wake {
            ctx.request_repaint_after(delay);
        }
    }
}

impl Drop for RustBoardApp {
    fn drop(&mut self) {
        if self.dirty {
            self.save_now();
        }
    }
}
