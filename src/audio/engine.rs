//! Dedicated audio worker thread.
//!
//! The UI and the hotkey listener never touch audio streams directly: they send `Command`s
//! through a channel and read `EngineEvent`s back. The worker owns the rodio `OutputStream`
//! and all `Sink`s, so stopping, volume changes and device switches are deterministic.

use super::commands::{Command, EndReason, EngineEvent, InstanceId};
use super::device;
use super::mic::{self, MicStream};
use cpal::traits::DeviceTrait;
use rodio::decoder::DecoderError;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const REAP_INTERVAL: Duration = Duration::from_millis(50);
const DEVICE_CHECK_INTERVAL: Duration = Duration::from_millis(1500);
const LEVEL_INTERVAL: Duration = Duration::from_millis(100);

/// Handle used by the UI and the hotkey layer to control the audio worker thread.
pub struct AudioEngine {
    tx: Sender<Command>,
    rx: Receiver<EngineEvent>,
    thread: Option<JoinHandle<()>>,
}

impl AudioEngine {
    /// Starts the worker thread. The initial devices are opened on the worker, never on the caller.
    /// `wanted_device` selects the output (None = system default). `wanted_input` is the chosen
    /// microphone; it is only captured when `mic_passthrough` (the manual monitoring switch) is on.
    pub fn spawn(
        master_volume: f32,
        limit: usize,
        wanted_device: Option<String>,
        wanted_input: Option<String>,
        mic_passthrough: bool,
    ) -> Self {
        let (tx, cmd_rx) = mpsc::channel();
        let (evt_tx, rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("rustboard-audio".into())
            .spawn(move || {
                let mic_device = wanted_input
                    .map(|name| name.trim().to_string())
                    .filter(|name| !name.is_empty());
                let mut worker = Worker {
                    evt_tx,
                    stream: None,
                    device_name: None,
                    out_format: None,
                    instances: Vec::new(),
                    master: clamp01(master_volume),
                    limit: limit.max(1),
                    next_id: 1,
                    paused: false,
                    last_device_check: Instant::now(),
                    mic: None,
                    input_name: None,
                    mic_device,
                    mic_enabled: mic_passthrough,
                    last_level: Instant::now(),
                };
                worker.mic_enabled = worker.mic_enabled && worker.mic_device.is_some();
                worker.apply_device(wanted_device, true);
                worker.apply_input();
                worker.run(cmd_rx);
            })
            .ok();
        Self { tx, rx, thread }
    }

    /// Cloneable command channel, shared with the global hotkey listener thread.
    pub fn sender(&self) -> Sender<Command> {
        self.tx.clone()
    }

    /// Sends a command without blocking; a closed worker is reported via events instead.
    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }

    /// Drains worker events without blocking the UI thread.
    pub fn poll_events(&self) -> Vec<EngineEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            events.push(event);
        }
        events
    }
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

struct Instance {
    id: InstanceId,
    sound_id: String,
    sink: Sink,
    sound_volume: f32,
}

/// An output stream that was just opened, with the name and format it really got.
struct OpenedOutput {
    stream: OutputStream,
    handle: OutputStreamHandle,
    name: String,
    format: Option<(u32, u16)>,
}

struct Worker {
    evt_tx: Sender<EngineEvent>,
    stream: Option<(OutputStream, OutputStreamHandle)>,
    device_name: Option<String>,
    /// Sample rate and channel count of the open output stream, used to format microphone audio.
    out_format: Option<(u32, u16)>,
    instances: Vec<Instance>,
    master: f32,
    limit: usize,
    next_id: InstanceId,
    paused: bool,
    last_device_check: Instant,
    /// Active microphone passthrough (capture stream + its own sink on the output stream).
    mic: Option<MicStream>,
    /// Device currently being captured; `Some` only while passthrough is running.
    input_name: Option<String>,
    /// Microphone chosen by the user; remembered while passthrough is off.
    mic_device: Option<String>,
    /// Manual monitoring/passthrough switch. Nothing is captured while this is false.
    mic_enabled: bool,
    last_level: Instant,
}

impl Worker {
    fn emit(&self, event: EngineEvent) {
        let _ = self.evt_tx.send(event);
    }

    fn run(&mut self, cmd_rx: Receiver<Command>) {
        loop {
            // Idle: block until a command arrives (no polling, no CPU use).
            // Playing sounds or passing a microphone through: wake periodically to notice sounds
            // that ended naturally, report mic levels and detect disconnected devices.
            let busy = !self.instances.is_empty() || self.mic.is_some();
            let command = if !busy {
                match cmd_rx.recv() {
                    Ok(cmd) => Some(cmd),
                    Err(_) => break,
                }
            } else {
                match cmd_rx.recv_timeout(REAP_INTERVAL) {
                    Ok(cmd) => Some(cmd),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            };

            match command {
                Some(Command::Shutdown) => break,
                Some(cmd) => self.handle(cmd),
                None => {}
            }
            self.reap();
            // Pause is meaningless with nothing playing; otherwise the next sound would start paused.
            if self.instances.is_empty() && self.paused {
                self.paused = false;
                self.emit(EngineEvent::Paused(false));
            }
            if let Some(mic) = &self.mic {
                if self.last_level.elapsed() >= LEVEL_INTERVAL {
                    self.last_level = Instant::now();
                    let peak = mic.shared.take_peak();
                    self.emit(EngineEvent::InputLevel(peak));
                }
            }
            let busy = !self.instances.is_empty() || self.mic.is_some();
            if busy && self.last_device_check.elapsed() >= DEVICE_CHECK_INTERVAL {
                self.last_device_check = Instant::now();
                self.verify_device();
                self.verify_input();
            }
        }
        self.mic = None;
        self.stop_all_instances();
        self.stream = None;
    }

    fn emit_devices(&self) {
        self.emit(EngineEvent::Devices {
            outputs: device::output_device_names(),
            inputs: device::input_device_names(),
            current_output: self.device_name.clone(),
            current_input: self.input_name.clone(),
        });
    }

    /// Reconciles the running microphone capture with the chosen device and the manual
    /// monitoring switch. Never falls back to a different microphone: if the chosen one cannot
    /// be opened the switch is turned off, the user is told, and the device choice is kept.
    fn apply_input(&mut self) {
        let desired = if self.mic_enabled {
            self.mic_device.clone()
        } else {
            None
        };
        if self.input_name == desired && self.mic.is_some() == desired.is_some() {
            return;
        }
        let previous = self.input_name.take();
        self.mic = None;
        let Some(name) = desired else {
            if previous.is_some() {
                self.emit(EngineEvent::InputChanged {
                    name: None,
                    note: None,
                });
            }
            return;
        };
        let fail = |worker: &mut Self, note: String| {
            worker.mic_enabled = false;
            worker.emit(EngineEvent::InputChanged {
                name: None,
                note: Some(note),
            });
        };
        let Some((out_rate, out_channels)) = self.out_format else {
            fail(
                self,
                "No audio output device is open, so microphone monitoring was turned off.".into(),
            );
            return;
        };
        let Some(dev) = device::find_input_device(&name) else {
            fail(
                self,
                format!(
                    "Microphone '{name}' is not available. Microphone monitoring was turned off."
                ),
            );
            return;
        };
        let evt_tx = self.evt_tx.clone();
        let on_error = move |message: String| {
            let _ = evt_tx.send(EngineEvent::Notice(message));
        };
        let opened = match &self.stream {
            Some((_, handle)) => mic::open_mic(&dev, handle, out_rate, out_channels, on_error),
            None => Err("no output stream is open".to_string()),
        };
        match opened {
            Ok(mic) => {
                self.mic = Some(mic);
                self.input_name = Some(name.clone());
                self.last_level = Instant::now();
                self.emit(EngineEvent::InputChanged {
                    name: Some(name),
                    note: None,
                });
            }
            Err(reason) => fail(
                self,
                format!(
                    "Could not start microphone '{name}': {reason}. Microphone monitoring was turned off."
                ),
            ),
        }
    }

    /// Called while passthrough is on: stops it cleanly if the input device disappears.
    fn verify_input(&mut self) {
        let Some(name) = self.input_name.clone() else {
            return;
        };
        if device::input_is_available(&name) {
            return;
        }
        self.mic = None;
        self.input_name = None;
        self.mic_enabled = false;
        self.emit(EngineEvent::InputChanged {
            name: None,
            note: Some(format!(
                "Microphone '{name}' was disconnected. Microphone monitoring was turned off."
            )),
        });
    }

    fn handle(&mut self, command: Command) {
        match command {
            Command::Play {
                sound_id,
                path,
                volume,
                looped,
            } => self.play(sound_id, path, volume, looped),
            Command::StopSound { sound_id } => {
                let mut i = 0;
                while i < self.instances.len() {
                    if self.instances[i].sound_id == sound_id {
                        let instance = self.instances.remove(i);
                        instance.sink.stop();
                        self.emit(EngineEvent::Ended {
                            instance: instance.id,
                            sound_id: instance.sound_id,
                            reason: EndReason::Stopped,
                        });
                    } else {
                        i += 1;
                    }
                }
            }
            Command::StopInstance { instance } => {
                if let Some(pos) = self.instances.iter().position(|i| i.id == instance) {
                    let instance = self.instances.remove(pos);
                    instance.sink.stop();
                    self.emit(EngineEvent::Ended {
                        instance: instance.id,
                        sound_id: instance.sound_id,
                        reason: EndReason::Stopped,
                    });
                }
            }
            Command::StopAll => self.stop_all_instances(),
            Command::SetPaused { paused } => {
                self.paused = paused;
                for instance in &self.instances {
                    if paused {
                        instance.sink.pause();
                    } else {
                        instance.sink.play();
                    }
                }
                self.emit(EngineEvent::Paused(paused));
            }
            Command::SetMasterVolume { volume } => {
                self.master = clamp01(volume);
                for instance in &self.instances {
                    instance
                        .sink
                        .set_volume(self.master * instance.sound_volume);
                }
            }
            Command::SetSoundVolume { sound_id, volume } => {
                let volume = clamp01(volume);
                for instance in &mut self.instances {
                    if instance.sound_id == sound_id {
                        instance.sound_volume = volume;
                        instance.sink.set_volume(self.master * volume);
                    }
                }
            }
            Command::SetLimit { limit } => self.limit = limit.max(1),
            Command::SwitchDevice { name } => self.apply_device(name, false),
            Command::SetInputDevice { name, passthrough } => {
                self.mic_device = name;
                self.mic_enabled = passthrough && self.mic_device.is_some();
                self.apply_input();
            }
            Command::EnumerateDevices => self.emit_devices(),
            Command::Shutdown => {}
        }
    }

    fn play(&mut self, sound_id: String, path: PathBuf, volume: f32, looped: bool) {
        // Free slots from sounds that finished since the last wake-up.
        self.reap();
        if self.instances.len() >= self.limit {
            self.emit(EngineEvent::LimitReached { limit: self.limit });
            return;
        }
        let Some((_, handle)) = self.stream.as_ref() else {
            self.emit(EngineEvent::PlayFailed {
                sound_id,
                message: "No audio output device is available.".into(),
            });
            return;
        };
        let display_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(error) => {
                self.emit(EngineEvent::PlayFailed {
                    sound_id,
                    message: open_error_message(&path, &error),
                });
                return;
            }
        };
        let sink = match Sink::try_new(handle) {
            Ok(sink) => sink,
            Err(error) => {
                self.emit(EngineEvent::PlayFailed {
                    sound_id,
                    message: format!("Could not start playback: {error}"),
                });
                return;
            }
        };

        // A fresh decoder per playback means the file is streamed, never fully loaded into RAM.
        let reader = BufReader::new(file);
        let decoded = if looped {
            Decoder::new_looped(reader).map(|source| sink.append(source))
        } else {
            Decoder::new(reader).map(|source| sink.append(source))
        };
        if let Err(error) = decoded {
            sink.stop();
            self.emit(EngineEvent::PlayFailed {
                sound_id,
                message: decode_error_message(&display_name, &error),
            });
            return;
        }

        let volume = clamp01(volume);
        sink.set_volume(self.master * volume);
        if self.paused {
            sink.pause();
        }
        let instance = self.next_id;
        self.next_id = self.next_id.wrapping_add(1);
        self.instances.push(Instance {
            id: instance,
            sound_id: sound_id.clone(),
            sink,
            sound_volume: volume,
        });
        self.emit(EngineEvent::Started { instance, sound_id });
    }

    /// Removes instances whose source finished on its own.
    fn reap(&mut self) {
        let mut i = 0;
        while i < self.instances.len() {
            if self.instances[i].sink.empty() {
                let instance = self.instances.remove(i);
                self.emit(EngineEvent::Ended {
                    instance: instance.id,
                    sound_id: instance.sound_id,
                    reason: EndReason::Natural,
                });
            } else {
                i += 1;
            }
        }
    }

    fn stop_all_instances(&mut self) {
        let drained = std::mem::take(&mut self.instances);
        for instance in drained {
            instance.sink.stop();
            self.emit(EngineEvent::Ended {
                instance: instance.id,
                sound_id: instance.sound_id,
                reason: EndReason::Stopped,
            });
        }
    }

    /// Stops playback, releases the old stream, then opens the requested (or default) device.
    /// An active microphone passthrough is rebuilt on the new stream.
    fn apply_device(&mut self, wanted: Option<String>, initial: bool) {
        self.stop_all_instances();
        self.mic = None;
        self.stream = None;
        self.device_name = None;
        self.out_format = None;
        self.paused = false;

        let wanted_name = wanted
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        let mut note: Option<String> = None;
        let mut opened: Option<OpenedOutput> = None;

        if let Some(name) = wanted_name {
            if let Some(dev) = device::find_output_device(name) {
                let format = dev
                    .default_output_config()
                    .ok()
                    .map(|config| (config.sample_rate().0, config.channels()));
                match OutputStream::try_from_device(&dev) {
                    Ok((stream, handle)) => {
                        opened = Some(OpenedOutput {
                            stream,
                            handle,
                            name: name.to_string(),
                            format,
                        })
                    }
                    Err(error) => {
                        note = Some(format!(
                            "Could not open output device '{name}' ({error}). Using the system default device instead."
                        ));
                    }
                }
            } else {
                note = Some(format!(
                    "Output device '{name}' is not available. Using the system default device instead."
                ));
            }
        }

        if opened.is_none() {
            match OutputStream::try_default() {
                Ok((stream, handle)) => {
                    let actual = device::default_device_name()
                        .unwrap_or_else(|| "System default".to_string());
                    opened = Some(OpenedOutput {
                        stream,
                        handle,
                        name: actual,
                        format: device::default_output_format(),
                    });
                }
                Err(error) => {
                    let _ = initial;
                    self.emit(EngineEvent::Notice(format!(
                        "No audio output device is available: {error}"
                    )));
                    if self.input_name.take().is_some() {
                        self.mic_enabled = false;
                        self.emit(EngineEvent::InputChanged {
                            name: None,
                            note: Some(
                                "No audio output device is open, so microphone monitoring was turned off."
                                    .into(),
                            ),
                        });
                    }
                    self.emit_devices();
                    return;
                }
            }
        }

        if let Some(opened) = opened {
            self.stream = Some((opened.stream, opened.handle));
            self.device_name = Some(opened.name.clone());
            self.out_format = opened.format;
            self.emit(EngineEvent::DeviceChanged {
                name: opened.name,
                note,
            });
        }
        self.emit_devices();

        // Re-open the microphone on the new stream so passthrough survives device switches.
        if self.input_name.take().is_some() {
            self.apply_input();
        }
    }

    /// Called only while sounds are playing: detects a disconnected device and falls back safely.
    fn verify_device(&mut self) {
        let Some(current) = self.device_name.clone() else {
            // No stream yet; retry the default device (for example after plugging in headphones).
            self.apply_device(None, false);
            return;
        };
        if current == "System default" || device::device_is_available(&current) {
            return;
        }
        let lost = current.clone();
        self.apply_device(None, false);
        self.emit(EngineEvent::Notice(format!(
            "Output device '{lost}' was disconnected. Playback stopped and the system default device was opened."
        )));
    }
}

fn clamp01(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    }
}

fn open_error_message(path: &Path, error: &std::io::Error) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    match error.kind() {
        std::io::ErrorKind::NotFound => format!(
            "File not found: '{name}'. The file may have been moved, renamed, or is on a drive that is not connected."
        ),
        std::io::ErrorKind::PermissionDenied => {
            format!("Access denied while opening '{name}'. Check the file permissions.")
        }
        _ => format!("Could not open '{name}': {error}"),
    }
}

fn decode_error_message(name: &str, error: &DecoderError) -> String {
    match error {
        DecoderError::UnrecognizedFormat => format!(
            "'{name}' is not a supported or valid audio file. Supported formats: WAV, MP3, OGG, FLAC."
        ),
        DecoderError::IoError(io) => format!("Could not read '{name}': {io}"),
        other => format!("Could not decode '{name}': {other}"),
    }
}

/// Reads the total duration of an audio file using the same decoder as playback.
/// Intended to run on a short-lived background thread, never inside a UI frame.
pub fn probe_duration(path: &Path) -> Option<u64> {
    let file = File::open(path).ok()?;
    let mut decoder = Decoder::new(BufReader::new(file)).ok()?;
    // MP3 streams have no frame count in their header (symphonia reports 0 ms), so fall
    // back to decoding once and counting samples. Cheap enough for sound clips.
    if let Some(duration) = decoder.total_duration() {
        let ms = u64::try_from(duration.as_millis()).unwrap_or(u64::MAX);
        if ms > 0 {
            return Some(ms);
        }
    }
    let channels = u64::from(decoder.channels().max(1));
    let sample_rate = u64::from(decoder.sample_rate().max(1));
    let samples = decoder.by_ref().fold(0u64, |count, _| count + 1);
    Some((samples * 1000) / (sample_rate * channels))
}
