//! Global shortcut registration plus a listener thread that triggers playback.
//!
//! `GlobalHotKeyManager` lives on the UI thread (global-hotkey creates a hidden window there and
//! relies on that thread pumping Windows messages, which the eframe/winit loop does). The
//! listener thread only waits on the crate's global event channel and sends `Play` commands
//! straight to the audio worker, so shortcuts keep working when the window is minimized and
//! egui is not drawing frames.

use crate::audio::commands::Command;
use crate::hotkeys::keys;
use crate::models::{HotkeyBinding, Sound};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Ignores repeated presses of the same shortcut within this window.
const REPEAT_GUARD: Duration = Duration::from_millis(200);

#[derive(Debug, Clone)]
struct PlayTarget {
    sound_id: String,
    path: PathBuf,
    volume: f32,
    looped: bool,
}

struct Registered {
    id: u32,
    hotkey: HotKey,
    binding: HotkeyBinding,
    sound_id: String,
}

pub struct Hotkeys {
    manager: Result<GlobalHotKeyManager, String>,
    registered: Vec<Registered>,
    targets: Arc<Mutex<HashMap<u32, PlayTarget>>>,
    repaint: Arc<Mutex<Option<egui::Context>>>,
    /// sound id -> human readable registration failure
    failures: HashMap<String, String>,
}

impl Hotkeys {
    pub fn new(cmd_tx: Sender<Command>) -> Self {
        let manager =
            GlobalHotKeyManager::new().map_err(|e| format!("Global hotkeys are unavailable: {e}"));
        let targets: Arc<Mutex<HashMap<u32, PlayTarget>>> = Arc::default();
        let repaint: Arc<Mutex<Option<egui::Context>>> = Arc::default();
        spawn_listener(Arc::clone(&targets), cmd_tx, Arc::clone(&repaint));
        Self {
            manager,
            registered: Vec::new(),
            targets,
            repaint,
            failures: HashMap::new(),
        }
    }

    /// Lets the listener wake the UI when a shortcut fires while the window is idle.
    pub fn attach_repaint(&self, ctx: &egui::Context) {
        if let Ok(mut slot) = self.repaint.lock() {
            *slot = Some(ctx.clone());
        }
    }

    /// Per-sound registration failures from the last `sync` call.
    pub fn failures(&self) -> &HashMap<String, String> {
        &self.failures
    }

    pub fn registered_count(&self) -> usize {
        self.registered.len()
    }

    /// Set when the global hotkey backend itself could not start.
    pub fn backend_error(&self) -> Option<&str> {
        self.manager.as_ref().err().map(String::as_str)
    }

    /// Reconciles registered shortcuts with the current sounds and the enable flag.
    /// Never panics: every failure is reported per sound in `failures()`.
    pub fn sync(&mut self, sounds: &[Sound], enabled: bool) {
        let mut desired: Vec<(String, HotkeyBinding, HotKey)> = Vec::new();
        let mut failures: HashMap<String, String> = HashMap::new();

        if enabled {
            let mut seen: HashMap<u32, String> = HashMap::new();
            for sound in sounds {
                let Some(binding) = sound.hotkey.as_ref() else {
                    continue;
                };
                if let Err(message) = keys::validate_binding(binding) {
                    failures.insert(sound.id.clone(), message);
                    continue;
                }
                let Some(hotkey) = keys::to_hotkey(binding) else {
                    failures.insert(
                        sound.id.clone(),
                        format!(
                            "Key '{}' is not supported for global shortcuts.",
                            binding.key
                        ),
                    );
                    continue;
                };
                if let Some(first) = seen.get(&hotkey.id()) {
                    failures.insert(
                        sound.id.clone(),
                        format!(
                            "Same shortcut as '{first}'. Only one sound can use a shortcut at a time."
                        ),
                    );
                    continue;
                }
                seen.insert(hotkey.id(), sound.name.clone());
                desired.push((sound.id.clone(), binding.clone(), hotkey));
            }
        }

        match &self.manager {
            Ok(manager) => {
                // Drop shortcuts that were removed or changed first, freeing them for re-use.
                self.registered.retain(|reg| {
                    let keep = desired.iter().any(|(sound_id, binding, hotkey)| {
                        sound_id == &reg.sound_id
                            && binding == &reg.binding
                            && hotkey.id() == reg.id
                    });
                    if !keep {
                        let _ = manager.unregister(reg.hotkey);
                    }
                    keep
                });
                for (sound_id, binding, hotkey) in desired {
                    if self.registered.iter().any(|r| r.sound_id == sound_id) {
                        continue;
                    }
                    let id = hotkey.id();
                    match manager.register(hotkey) {
                        Ok(()) => self.registered.push(Registered {
                            id,
                            hotkey,
                            binding,
                            sound_id,
                        }),
                        Err(error) => {
                            failures.insert(
                                sound_id,
                                format!(
                                    "Windows refused this shortcut ({error}). It may be reserved by Windows or another application."
                                ),
                            );
                        }
                    }
                }
            }
            Err(message) => {
                for (sound_id, _, _) in desired {
                    failures.insert(sound_id, message.clone());
                }
            }
        }

        // Publish the trigger table read by the listener thread.
        if let Ok(mut targets) = self.targets.lock() {
            targets.clear();
            for reg in &self.registered {
                if let Some(sound) = sounds.iter().find(|s| s.id == reg.sound_id) {
                    targets.insert(
                        reg.id,
                        PlayTarget {
                            sound_id: sound.id.clone(),
                            path: sound.path.clone(),
                            volume: sound.volume,
                            looped: sound.looped,
                        },
                    );
                }
            }
        }
        self.failures = failures;
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        if let Ok(manager) = &self.manager {
            for reg in self.registered.drain(..) {
                let _ = manager.unregister(reg.hotkey);
            }
        }
        if let Ok(mut targets) = self.targets.lock() {
            targets.clear();
        }
    }
}

fn spawn_listener(
    targets: Arc<Mutex<HashMap<u32, PlayTarget>>>,
    cmd_tx: Sender<Command>,
    repaint: Arc<Mutex<Option<egui::Context>>>,
) {
    let _ = thread::Builder::new()
        .name("rustboard-hotkeys".into())
        .spawn(move || {
            let events = GlobalHotKeyEvent::receiver().clone();
            let mut last_trigger: HashMap<u32, Instant> = HashMap::new();
            // Blocks between presses: no polling and no CPU use while idle.
            while let Ok(event) = events.recv() {
                if event.state != HotKeyState::Pressed {
                    continue;
                }
                let now = Instant::now();
                let repeated = last_trigger
                    .get(&event.id)
                    .map(|t| now.duration_since(*t) < REPEAT_GUARD)
                    .unwrap_or(false);
                if repeated {
                    continue;
                }
                last_trigger.insert(event.id, now);

                let target = targets
                    .lock()
                    .ok()
                    .and_then(|map| map.get(&event.id).cloned());
                let Some(target) = target else {
                    continue;
                };
                let _ = cmd_tx.send(Command::Play {
                    sound_id: target.sound_id,
                    path: target.path,
                    volume: target.volume,
                    looped: target.looped,
                });
                if let Some(ctx) = repaint.lock().ok().and_then(|slot| slot.clone()) {
                    ctx.request_repaint();
                }
            }
        });
}
