//! Typed messages between the UI/hotkey layer and the audio worker thread.

use std::path::PathBuf;

pub type InstanceId = u64;

/// Commands sent to the audio engine worker.
#[derive(Debug, Clone)]
pub enum Command {
    Play {
        sound_id: String,
        path: PathBuf,
        /// Individual sound volume (0.0..=1.0). Master volume is applied by the engine.
        volume: f32,
        looped: bool,
    },
    /// Stops every instance of one sound.
    StopSound {
        sound_id: String,
    },
    /// Stops one specific playback instance.
    StopInstance {
        instance: InstanceId,
    },
    StopAll,
    /// Pauses or resumes every active instance.
    SetPaused {
        paused: bool,
    },
    /// Updates master volume immediately for all active instances.
    SetMasterVolume {
        volume: f32,
    },
    /// Updates the per-sound volume for instances of a sound that are already playing.
    SetSoundVolume {
        sound_id: String,
        volume: f32,
    },
    /// Updates the simultaneous playback limit.
    SetLimit {
        limit: usize,
    },
    /// Opens the named device, or the system default when `None`.
    SwitchDevice {
        name: Option<String>,
    },
    /// Chooses the microphone (`name == None` means none) and whether the manual
    /// monitoring/passthrough switch is on. Nothing is captured while `passthrough` is false.
    SetInputDevice {
        name: Option<String>,
        passthrough: bool,
    },
    /// Enumerates output and input devices and reports them with `EngineEvent::Devices`.
    EnumerateDevices,
    /// Stops playback and exits the worker thread.
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EndReason {
    Natural,
    Stopped,
    Error,
}

/// Events sent from the audio engine worker back to the UI.
#[derive(Debug, Clone)]
pub enum EngineEvent {
    Started {
        instance: InstanceId,
        sound_id: String,
    },
    Ended {
        instance: InstanceId,
        sound_id: String,
        reason: EndReason,
    },
    /// A play request was refused because the simultaneous playback limit was reached.
    LimitReached {
        limit: usize,
    },
    /// A play request failed (missing file, unsupported/corrupt audio, no output device).
    PlayFailed {
        sound_id: String,
        message: String,
    },
    Paused(bool),
    Devices {
        outputs: Vec<String>,
        inputs: Vec<String>,
        current_output: Option<String>,
        current_input: Option<String>,
    },
    /// The active output device changed (user request, fallback, or device loss).
    DeviceChanged {
        name: String,
        note: Option<String>,
    },
    /// Microphone passthrough changed. `name == None` means it is off; `note` explains failures.
    InputChanged {
        name: Option<String>,
        note: Option<String>,
    },
    /// Peak microphone level (0.0..=1.0) since the previous report, for the Settings meter.
    InputLevel(f32),
    /// A non-fatal engine notice for the user (e.g. device disconnected).
    Notice(String),
}
