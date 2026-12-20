//! Runtime checks for the audio worker thread against real Windows output devices.
//!
//! These tests are `#[ignore]` because they open audio hardware, take several seconds and
//! depend on the machine having an output device. Run them explicitly:
//!
//! ```text
//! $env:RB_TEST_AUDIO_DIR = 'D:\path\to\audio\files'   # optional, each of .wav .mp3 .ogg .flac
//! cargo test --target x86_64-pc-windows-gnu --test audio_engine_runtime -- --ignored --nocapture
//! ```
//!
//! When `RB_TEST_AUDIO_DIR` is not set (or a format is missing there), a generated WAV tone is
//! used so the test still exercises real playback without committing binary fixtures.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rustboard::audio::{probe_duration, AudioEngine, Command, EndReason, EngineEvent};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fixture_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("rustboard-audio-test");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Writes a mono 16-bit PCM WAV sine tone (no external encoder needed).
fn write_tone_wav(path: &Path, seconds: f32, frequency: f32) -> PathBuf {
    let sample_rate = 44_100u32;
    let samples = (sample_rate as f32 * seconds) as u32;
    let data_len = samples * 2;
    let mut file = File::create(path).expect("create test wav");
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(36 + data_len).to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap(); // PCM
    file.write_all(&1u16.to_le_bytes()).unwrap(); // mono
    file.write_all(&sample_rate.to_le_bytes()).unwrap();
    file.write_all(&(sample_rate * 2).to_le_bytes()).unwrap();
    file.write_all(&2u16.to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&data_len.to_le_bytes()).unwrap();
    for i in 0..samples {
        let t = i as f32 / sample_rate as f32;
        let value = ((t * frequency * TAU).sin() * 0.25 * i16::MAX as f32) as i16;
        file.write_all(&value.to_le_bytes()).unwrap();
    }
    path.to_path_buf()
}

struct Harness {
    engine: AudioEngine,
    queue: VecDeque<EngineEvent>,
}

impl Harness {
    fn start(limit: usize) -> (Self, Option<String>) {
        Self::start_with_input(limit, None, false)
    }

    fn start_with_input(
        limit: usize,
        wanted_input: Option<String>,
        mic_passthrough: bool,
    ) -> (Self, Option<String>) {
        let engine = AudioEngine::spawn(0.5, limit, None, wanted_input, mic_passthrough);
        let mut h = Self {
            engine,
            queue: VecDeque::new(),
        };
        let startup = h.wait_for(Duration::from_secs(5), |e| {
            matches!(e, EngineEvent::DeviceChanged { .. })
        });
        let device = match startup {
            Some(EngineEvent::DeviceChanged { name, note }) => {
                assert!(note.is_none(), "unexpected startup note: {note:?}");
                Some(name)
            }
            other => {
                // Headless machine with no output device: report and let the caller skip.
                eprintln!("no output device ({other:?}); skipping hardware assertions");
                None
            }
        };
        (h, device)
    }

    fn send(&self, command: Command) {
        self.engine.send(command);
    }

    fn wait_for(
        &mut self,
        timeout: Duration,
        mut predicate: impl FnMut(&EngineEvent) -> bool,
    ) -> Option<EngineEvent> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(pos) = self.queue.iter().position(&mut predicate) {
                return self.queue.remove(pos);
            }
            if Instant::now() >= deadline {
                return None;
            }
            self.pump();
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    fn pump(&mut self) {
        self.queue.extend(self.engine.poll_events());
    }

    fn drain(&mut self) -> Vec<EngineEvent> {
        self.pump();
        self.queue.drain(..).collect()
    }

    fn play(&self, id: &str, path: &Path, looped: bool) {
        self.send(Command::Play {
            sound_id: id.to_string(),
            path: path.to_path_buf(),
            volume: 1.0,
            looped,
        });
    }

    fn expect_started(&mut self, timeout: Duration) -> u64 {
        match self.wait_for(timeout, |e| matches!(e, EngineEvent::Started { .. })) {
            Some(EngineEvent::Started { instance, .. }) => instance,
            other => panic!("expected Started, got {other:?}"),
        }
    }

    fn expect_ended(&mut self, timeout: Duration, want: Option<EndReason>) -> (u64, EndReason) {
        let match_reason = |reason: &EndReason| want.as_ref().map(|w| w == reason).unwrap_or(true);
        match self.wait_for(
            timeout,
            |e| matches!(e, EngineEvent::Ended { reason, .. } if match_reason(reason)),
        ) {
            Some(EngineEvent::Ended {
                instance, reason, ..
            }) => (instance, reason),
            other => panic!("expected Ended({want:?}), got {other:?}"),
        }
    }
}

fn env_fixture(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("RB_TEST_AUDIO_DIR")?;
    let path = PathBuf::from(dir).join(name);
    path.is_file().then_some(path)
}

#[test]
#[ignore = "opens real audio hardware"]
fn probe_duration_for_every_supported_format() {
    let dir = fixture_dir();
    let wav = write_tone_wav(&dir.join("probe-1s.wav"), 1.0, 440.0);
    let wav_ms = probe_duration(&wav).expect("wav duration");
    assert!(
        (950..=1050).contains(&wav_ms),
        "wav duration out of range: {wav_ms} ms"
    );

    for (name, expect_ms) in [
        ("beep.wav", 1200u64),
        ("bruh.mp3", 600),
        ("ghost.ogg", 2500),
        ("lofi.flac", 3000),
    ] {
        if let Some(path) = env_fixture(name) {
            let ms = probe_duration(&path);
            println!("probe {name}: {ms:?} ms (expected ~{expect_ms})");
            let ms = ms.unwrap_or_else(|| panic!("{name} should decode"));
            assert!(
                ms.abs_diff(expect_ms) <= 120,
                "{name} duration {ms} ms differs from expected {expect_ms} ms"
            );
        } else {
            println!("skip probe {name}: RB_TEST_AUDIO_DIR has no {name}");
        }
    }

    let corrupt = dir.join("probe-corrupt.mp3");
    fs::write(&corrupt, b"this is not audio").unwrap();
    assert_eq!(probe_duration(&corrupt), None);
    assert_eq!(probe_duration(&dir.join("does-not-exist.wav")), None);
}

#[test]
#[ignore = "opens real audio hardware"]
fn plays_every_supported_format_and_reports_bad_files() {
    let (mut h, Some(_device)) = Harness::start(16) else {
        return;
    };
    let dir = fixture_dir();
    let generated = write_tone_wav(&dir.join("play-300ms.wav"), 0.3, 523.0);

    let wav = env_fixture("beep.wav").unwrap_or_else(|| generated.clone());
    let cases: Vec<(&str, PathBuf)> = vec![
        ("wav", wav),
        (
            "mp3",
            env_fixture("bruh.mp3").unwrap_or_else(|| generated.clone()),
        ),
        (
            "ogg",
            env_fixture("ghost.ogg").unwrap_or_else(|| generated.clone()),
        ),
        (
            "flac",
            env_fixture("lofi.flac").unwrap_or_else(|| generated.clone()),
        ),
    ];
    for (label, path) in cases {
        let started = Instant::now();
        h.play(label, &path, false);
        let instance = h.expect_started(Duration::from_secs(3));
        let (ended_instance, reason) =
            h.expect_ended(Duration::from_secs(8), Some(EndReason::Natural));
        assert_eq!(instance, ended_instance);
        assert_eq!(reason, EndReason::Natural);
        println!(
            "{label}: decoded and played '{}' in {:?}",
            path.display(),
            started.elapsed()
        );
    }

    // Corrupt file: rejected by the decoder with a readable message, never started.
    let corrupt = dir.join("play-corrupt.mp3");
    fs::write(&corrupt, b"definitely not an mp3").unwrap();
    h.play("corrupt", &corrupt, false);
    match h.wait_for(Duration::from_secs(3), |e| {
        matches!(e, EngineEvent::PlayFailed { .. })
    }) {
        Some(EngineEvent::PlayFailed { sound_id, message }) => {
            assert_eq!(sound_id, "corrupt");
            println!("corrupt file message: {message}");
            assert!(!message.is_empty());
        }
        other => panic!("expected PlayFailed for corrupt file, got {other:?}"),
    }

    // Missing file: readable failure, engine keeps working afterwards.
    let missing = dir.join("no-such-file.wav");
    h.play("missing", &missing, false);
    match h.wait_for(Duration::from_secs(3), |e| {
        matches!(e, EngineEvent::PlayFailed { .. })
    }) {
        Some(EngineEvent::PlayFailed { message, .. }) => {
            println!("missing file message: {message}");
            assert!(
                message.to_lowercase().contains("not found")
                    || message.to_lowercase().contains("could not open")
            );
        }
        other => panic!("expected PlayFailed for missing file, got {other:?}"),
    }

    // The engine must still play after failures.
    h.play("after-failures", &generated, false);
    h.expect_started(Duration::from_secs(3));
    h.expect_ended(Duration::from_secs(3), Some(EndReason::Natural));
}

#[test]
#[ignore = "opens real audio hardware"]
fn default_sixteen_limit_refuses_extra_and_recovers() {
    let (mut h, Some(_device)) = Harness::start(16) else {
        return;
    };
    let long = write_tone_wav(&fixture_dir().join("limit-2s.wav"), 2.0, 330.0);
    let short = write_tone_wav(&fixture_dir().join("limit-300ms.wav"), 0.3, 880.0);

    for i in 0..16 {
        h.play(&format!("layer-{i}"), &long, false);
    }
    let mut started = 0;
    while started < 16 {
        if let Some(EngineEvent::Started { .. }) = h.wait_for(Duration::from_secs(3), |e| {
            matches!(e, EngineEvent::Started { .. })
        }) {
            started += 1;
        } else {
            panic!("only {started} of 16 playbacks started");
        }
    }
    assert!(
        h.wait_for(Duration::from_millis(200), |e| matches!(
            e,
            EngineEvent::LimitReached { .. }
        ))
        .is_none(),
        "limit must not trigger with exactly 16 playbacks"
    );

    h.play("seventeenth", &short, false);
    match h.wait_for(Duration::from_secs(2), |e| {
        matches!(e, EngineEvent::LimitReached { .. })
    }) {
        Some(EngineEvent::LimitReached { limit }) => assert_eq!(limit, 16),
        other => panic!("expected LimitReached(16), got {other:?}"),
    }

    // Raising the limit from the UI must let more sounds through immediately.
    h.send(Command::SetLimit { limit: 17 });
    h.play("seventeenth-retry", &short, false);
    h.expect_started(Duration::from_secs(2));

    h.send(Command::StopAll);
    let mut stopped = 0;
    while stopped < 17 {
        match h.wait_for(Duration::from_secs(3), |e| {
            matches!(
                e,
                EngineEvent::Ended {
                    reason: EndReason::Stopped,
                    ..
                }
            )
        }) {
            Some(_) => stopped += 1,
            None => panic!("StopAll stopped only {stopped} of 17 playbacks"),
        }
    }

    // Slots are free again after Stop All.
    h.play("after-stop-all", &short, false);
    h.expect_started(Duration::from_secs(2));
    h.expect_ended(Duration::from_secs(3), Some(EndReason::Natural));
}

#[test]
#[ignore = "opens real audio hardware"]
fn looped_sound_keeps_playing_until_stopped() {
    let (mut h, Some(_device)) = Harness::start(16) else {
        return;
    };
    let tone = write_tone_wav(&fixture_dir().join("loop-300ms.wav"), 0.3, 440.0);

    h.play("loop", &tone, true);
    let instance = h.expect_started(Duration::from_secs(3));
    // More than three full passes of the 300 ms file.
    std::thread::sleep(Duration::from_millis(1100));
    h.pump();
    assert!(
        !h.queue
            .iter()
            .any(|e| matches!(e, EngineEvent::Ended { instance: i, .. } if *i == instance)),
        "looped playback ended on its own"
    );

    h.send(Command::StopSound {
        sound_id: "loop".into(),
    });
    let (ended, reason) = h.expect_ended(Duration::from_secs(2), Some(EndReason::Stopped));
    assert_eq!(ended, instance);
    assert_eq!(reason, EndReason::Stopped);
}

#[test]
#[ignore = "opens real audio hardware"]
fn pause_resume_and_pause_cleared_when_nothing_plays() {
    let (mut h, Some(_device)) = Harness::start(16) else {
        return;
    };
    let medium = write_tone_wav(&fixture_dir().join("pause-700ms.wav"), 0.7, 392.0);
    let short = write_tone_wav(&fixture_dir().join("pause-300ms.wav"), 0.3, 587.0);

    // Pause holds playback, resume lets it finish.
    h.play("paused", &medium, false);
    h.expect_started(Duration::from_secs(2));
    h.send(Command::SetPaused { paused: true });
    assert!(matches!(
        h.wait_for(Duration::from_secs(2), |e| matches!(
            e,
            EngineEvent::Paused(true)
        )),
        Some(EngineEvent::Paused(true))
    ));
    std::thread::sleep(Duration::from_millis(900));
    h.pump();
    assert!(
        !h.queue
            .iter()
            .any(|e| matches!(e, EngineEvent::Ended { .. })),
        "a paused sound must not finish while paused"
    );
    h.send(Command::SetPaused { paused: false });
    assert!(matches!(
        h.wait_for(Duration::from_secs(2), |e| matches!(
            e,
            EngineEvent::Paused(false)
        )),
        Some(EngineEvent::Paused(false))
    ));
    h.expect_ended(Duration::from_secs(3), Some(EndReason::Natural));

    // Regression: pausing then Stop All must clear the paused state, so the next sound plays.
    h.play("paused-then-stopped", &medium, false);
    h.expect_started(Duration::from_secs(2));
    h.send(Command::SetPaused { paused: true });
    h.wait_for(Duration::from_secs(2), |e| {
        matches!(e, EngineEvent::Paused(true))
    });
    h.send(Command::StopAll);
    h.expect_ended(Duration::from_secs(2), Some(EndReason::Stopped));

    h.play("after-pause-stop", &short, false);
    h.expect_started(Duration::from_secs(2));
    h.expect_ended(Duration::from_secs(3), Some(EndReason::Natural));

    // Volume commands must not disturb active playback.
    h.play("volume", &short, false);
    h.expect_started(Duration::from_secs(2));
    h.send(Command::SetMasterVolume { volume: 0.25 });
    h.send(Command::SetSoundVolume {
        sound_id: "volume".into(),
        volume: 0.6,
    });
    h.expect_ended(Duration::from_secs(3), Some(EndReason::Natural));
}

#[test]
#[ignore = "opens real audio hardware"]
fn device_enumeration_switch_and_fallback() {
    let (mut h, Some(default_name)) = Harness::start(16) else {
        return;
    };

    h.send(Command::EnumerateDevices);
    let devices = match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::Devices { .. })
    }) {
        Some(EngineEvent::Devices {
            outputs,
            inputs,
            current_output,
            current_input,
        }) => {
            assert_eq!(current_output.as_deref(), Some(default_name.as_str()));
            assert_eq!(current_input, None);
            println!("input devices: {inputs:?}");
            outputs
        }
        other => panic!("expected Devices, got {other:?}"),
    };
    println!("output devices: {devices:?}");
    assert!(
        !devices.is_empty(),
        "a default device exists, so the list cannot be empty"
    );

    // Unknown device name: falls back to the default and explains why.
    h.send(Command::SwitchDevice {
        name: Some("RustBoard Nonexistent Output 12345".into()),
    });
    match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::DeviceChanged { .. })
    }) {
        Some(EngineEvent::DeviceChanged { name, note }) => {
            println!("unknown device -> {name} note={note:?}");
            assert_eq!(name, default_name);
            assert!(note.unwrap_or_default().contains("not available"));
        }
        other => panic!("expected DeviceChanged fallback, got {other:?}"),
    }
    // The Devices event after a switch reports the new current device.
    assert!(matches!(
        h.wait_for(Duration::from_secs(3), |e| matches!(
            e,
            EngineEvent::Devices { .. }
        )),
        Some(EngineEvent::Devices { .. })
    ));

    // Every enumerated device either opens cleanly or falls back with a note.
    for device in &devices {
        h.send(Command::SwitchDevice {
            name: Some(device.clone()),
        });
        match h.wait_for(Duration::from_secs(5), |e| {
            matches!(e, EngineEvent::DeviceChanged { .. })
        }) {
            Some(EngineEvent::DeviceChanged { name, note }) => {
                println!("switch to '{device}' -> name='{name}' note={note:?}");
                if name.eq_ignore_ascii_case(device) {
                    assert!(
                        note.is_none(),
                        "opened device must not carry a warning note"
                    );
                } else {
                    assert_eq!(
                        name, default_name,
                        "fallback must land on the default device"
                    );
                    assert!(note.is_some(), "fallback must explain why");
                }
            }
            other => panic!("expected DeviceChanged for '{device}', got {other:?}"),
        }
        h.wait_for(Duration::from_secs(3), |e| {
            matches!(e, EngineEvent::Devices { .. })
        });
    }

    // Back to system default.
    h.send(Command::SwitchDevice { name: None });
    match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::DeviceChanged { .. })
    }) {
        Some(EngineEvent::DeviceChanged { name, note }) => {
            assert_eq!(name, default_name);
            assert!(note.is_none());
        }
        other => panic!("expected DeviceChanged for default, got {other:?}"),
    }
    h.wait_for(Duration::from_secs(3), |e| {
        matches!(e, EngineEvent::Devices { .. })
    });

    // Playback still works after all the switching.
    let tone = write_tone_wav(&fixture_dir().join("switch-300ms.wav"), 0.3, 440.0);
    h.play("after-switch", &tone, false);
    h.expect_started(Duration::from_secs(3));
    h.expect_ended(Duration::from_secs(3), Some(EndReason::Natural));
    assert!(h
        .drain()
        .iter()
        .all(|e| !matches!(e, EngineEvent::Notice(_))));
}

#[test]
#[ignore = "opens real audio hardware"]
fn microphone_passthrough_open_meter_switch_and_failure() {
    let (mut h, Some(default_name)) = Harness::start(16) else {
        return;
    };

    h.send(Command::EnumerateDevices);
    let inputs = match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::Devices { .. })
    }) {
        Some(EngineEvent::Devices { inputs, .. }) => inputs,
        other => panic!("expected Devices, got {other:?}"),
    };
    println!("input devices: {inputs:?}");
    if inputs.is_empty() {
        println!("skip microphone checks: no input device on this machine");
        return;
    }

    // Choosing a microphone WITHOUT the manual monitoring switch must do nothing at all:
    // no capture, no InputChanged, no levels.
    h.send(Command::SetInputDevice {
        name: Some(inputs[0].clone()),
        passthrough: false,
    });
    std::thread::sleep(Duration::from_millis(350));
    let passive = h.drain();
    assert!(
        !passive.iter().any(|e| matches!(
            e,
            EngineEvent::InputChanged { .. } | EngineEvent::InputLevel(_)
        )),
        "selecting a microphone must not start monitoring: {passive:?}"
    );
    // Switching the output while monitoring is off also leaves the microphone alone.
    h.send(Command::SwitchDevice { name: None });
    h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::DeviceChanged { .. })
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !h.drain().iter().any(|e| matches!(
            e,
            EngineEvent::InputChanged { .. } | EngineEvent::InputLevel(_)
        )),
        "output switch must not start monitoring"
    );

    // A missing microphone never falls back silently: monitoring turns off and explains why.
    h.send(Command::SetInputDevice {
        name: Some("RustBoard Nonexistent Microphone 12345".into()),
        passthrough: true,
    });
    match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::InputChanged { .. })
    }) {
        Some(EngineEvent::InputChanged { name, note }) => {
            assert_eq!(name, None);
            assert!(note.unwrap_or_default().contains("not available"));
        }
        other => panic!("expected InputChanged failure, got {other:?}"),
    }

    // At least one real input must open and report levels; every input either opens or is
    // refused with a note (busy / exclusive devices are tolerated, crashes are not).
    let mut opened_any = false;
    for device in &inputs {
        h.send(Command::SetInputDevice {
            name: Some(device.clone()),
            passthrough: true,
        });
        match h.wait_for(Duration::from_secs(5), |e| {
            matches!(e, EngineEvent::InputChanged { .. } | EngineEvent::Notice(_))
        }) {
            Some(EngineEvent::InputChanged { name, note }) => {
                println!("input '{device}' -> name={name:?} note={note:?}");
                assert!(
                    note.is_none(),
                    "successful open must not carry a warning note"
                );
                assert_eq!(name.as_deref(), Some(device.as_str()));
                opened_any = true;
                // The meter reports peaks (0.0..=1.0) even in a silent room.
                let level = h.wait_for(Duration::from_secs(2), |e| {
                    matches!(e, EngineEvent::InputLevel(_))
                });
                match level {
                    Some(EngineEvent::InputLevel(v)) => {
                        println!("input '{device}' level sample: {v}");
                        assert!((0.0..=1.0).contains(&v));
                    }
                    other => panic!("expected InputLevel from '{device}', got {other:?}"),
                }

                // While monitoring is active, sounds still play and report Ended normally.
                let tone = write_tone_wav(&fixture_dir().join("mic-300ms.wav"), 0.3, 440.0);
                h.play("with-mic", &tone, false);
                h.expect_started(Duration::from_secs(3));
                h.expect_ended(Duration::from_secs(3), Some(EndReason::Natural));

                // Switching the output device rebuilds passthrough on the new stream.
                h.send(Command::SwitchDevice { name: None });
                match h.wait_for(Duration::from_secs(5), |e| {
                    matches!(e, EngineEvent::InputChanged { .. })
                }) {
                    Some(EngineEvent::InputChanged { name, note }) => {
                        assert_eq!(name.as_deref(), Some(device.as_str()));
                        assert!(note.is_none(), "rebuilt passthrough failed: {note:?}");
                    }
                    other => panic!("expected InputChanged after output switch, got {other:?}"),
                }
                assert!(h
                    .wait_for(Duration::from_secs(3), |e| matches!(
                        e,
                        EngineEvent::DeviceChanged { name, .. } if *name == default_name
                    ))
                    .is_some());

                // Turning the manual switch off keeps the microphone choice but stops capture.
                h.send(Command::SetInputDevice {
                    name: Some(device.clone()),
                    passthrough: false,
                });
                match h.wait_for(Duration::from_secs(3), |e| {
                    matches!(e, EngineEvent::InputChanged { .. })
                }) {
                    Some(EngineEvent::InputChanged { name, note }) => {
                        assert_eq!(name, None);
                        assert_eq!(note, None);
                    }
                    other => panic!("expected InputChanged(off), got {other:?}"),
                }
                // Levels stop after monitoring is turned off.
                h.drain();
                std::thread::sleep(Duration::from_millis(350));
                assert!(
                    !h.drain()
                        .iter()
                        .any(|e| matches!(e, EngineEvent::InputLevel(_))),
                    "levels must stop when monitoring is off"
                );
            }
            Some(EngineEvent::Notice(message)) => println!("input '{device}' refused: {message}"),
            other => panic!("unexpected event for input '{device}': {other:?}"),
        }
    }
    assert!(opened_any, "no input device could be opened: {inputs:?}");

    // Re-enabling the same chosen microphone works without re-selecting the device.
    h.send(Command::SetInputDevice {
        name: Some(inputs[0].clone()),
        passthrough: true,
    });
    match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::InputChanged { .. })
    }) {
        Some(EngineEvent::InputChanged { name, note }) => {
            assert_eq!(name.as_deref(), Some(inputs[0].as_str()));
            assert!(note.is_none(), "re-enable failed: {note:?}");
        }
        other => panic!("expected InputChanged on re-enable, got {other:?}"),
    }
    h.send(Command::SetInputDevice {
        name: None,
        passthrough: false,
    });
    assert!(matches!(
        h.wait_for(Duration::from_secs(3), |e| matches!(
            e,
            EngineEvent::InputChanged { .. }
        )),
        Some(EngineEvent::InputChanged {
            name: None,
            note: None
        })
    ));

    // Startup with the saved switch ON opens monitoring; with it OFF nothing is captured even
    // though a microphone is saved in the config.
    let wanted = Some(inputs[0].clone());
    let (mut h2, Some(_device)) = Harness::start_with_input(4, wanted.clone(), true) else {
        return;
    };
    match h2.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::InputChanged { .. })
    }) {
        Some(EngineEvent::InputChanged { name, note }) => {
            println!(
                "startup monitoring '{:?}' -> name={name:?} note={note:?}",
                wanted
            );
            assert_eq!(name, wanted);
            assert!(note.is_none());
        }
        other => panic!("expected startup InputChanged, got {other:?}"),
    }
    assert!(matches!(
        h2.wait_for(Duration::from_secs(2), |e| matches!(
            e,
            EngineEvent::InputLevel(_)
        )),
        Some(EngineEvent::InputLevel(_))
    ));
    drop(h2);

    let (mut h3, Some(_device)) = Harness::start_with_input(4, wanted, false) else {
        return;
    };
    std::thread::sleep(Duration::from_millis(400));
    let passive = h3.drain();
    assert!(
        !passive.iter().any(|e| matches!(
            e,
            EngineEvent::InputChanged { .. } | EngineEvent::InputLevel(_)
        )),
        "startup with monitoring off must not capture: {passive:?}"
    );
    drop(h3);
}

/// Opens the recording endpoint whose name contains `key` and tracks its peak level.
fn open_capture_meter(key: &str) -> Option<(cpal::Stream, Arc<AtomicU32>)> {
    let device = cpal::default_host().input_devices().ok()?.find(|d| {
        d.name()
            .map(|n| n.to_ascii_lowercase().contains(key))
            .unwrap_or(false)
    })?;
    let supported = device.default_input_config().ok()?;
    let channels = supported.channels().max(1) as usize;
    let peak = Arc::new(AtomicU32::new(0));
    let sink = peak.clone();
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => device
            .build_input_stream::<f32, _, _>(
                &supported.config(),
                move |data: &[f32], _| {
                    for frame in data.chunks_exact(channels) {
                        let mono = frame.iter().sum::<f32>() / channels as f32;
                        sink.fetch_max(mono.abs().to_bits(), Ordering::Relaxed);
                    }
                },
                |_| {},
                None,
            )
            .ok()?,
        cpal::SampleFormat::I16 => device
            .build_input_stream::<i16, _, _>(
                &supported.config(),
                move |data: &[i16], _| {
                    for frame in data.chunks_exact(channels) {
                        let mono: f32 = frame
                            .iter()
                            .map(|s| cpal::Sample::to_sample::<f32>(*s))
                            .sum::<f32>()
                            / channels as f32;
                        sink.fetch_max(mono.abs().to_bits(), Ordering::Relaxed);
                    }
                },
                |_| {},
                None,
            )
            .ok()?,
        cpal::SampleFormat::U16 => device
            .build_input_stream::<u16, _, _>(
                &supported.config(),
                move |data: &[u16], _| {
                    for frame in data.chunks_exact(channels) {
                        let mono: f32 = frame
                            .iter()
                            .map(|s| cpal::Sample::to_sample::<f32>(*s))
                            .sum::<f32>()
                            / channels as f32;
                        sink.fetch_max(mono.abs().to_bits(), Ordering::Relaxed);
                    }
                },
                |_| {},
                None,
            )
            .ok()?,
        _ => return None,
    };
    stream.play().ok()?;
    Some((stream, peak))
}

/// End-to-end check of the "use in Discord/Roblox" chain on a machine with Voicemeeter
/// installed and running: sounds played to Voicemeeter Input must arrive at Voicemeeter Out B1
/// (the recording endpoint other apps select as their microphone). Skipped when Voicemeeter or
/// its B1 route is not set up, because that routing lives in Voicemeeter, not in RustBoard.
#[test]
#[ignore = "opens real audio hardware"]
fn voicemeeter_output_is_captured_on_virtual_mic_endpoint() {
    let engine = AudioEngine::spawn(1.0, 4, None, None, false);
    let mut h = Harness {
        engine,
        queue: VecDeque::new(),
    };
    if h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::DeviceChanged { .. })
    })
    .is_none()
    {
        return;
    }
    h.send(Command::EnumerateDevices);
    let outputs = match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::Devices { .. })
    }) {
        Some(EngineEvent::Devices { outputs, .. }) => outputs,
        _ => return,
    };
    let Some(vm_out) = outputs
        .iter()
        .find(|n| n.to_ascii_lowercase().contains("voicemeeter input"))
        .cloned()
    else {
        println!("skip: Voicemeeter Input output not present");
        return;
    };
    let Some((stream, peak)) = open_capture_meter("voicemeeter out b1") else {
        println!("skip: Voicemeeter Out B1 recording endpoint not present");
        return;
    };

    h.send(Command::SwitchDevice {
        name: Some(vm_out.clone()),
    });
    match h.wait_for(Duration::from_secs(5), |e| {
        matches!(e, EngineEvent::DeviceChanged { .. })
    }) {
        Some(EngineEvent::DeviceChanged { name, note }) => {
            assert_eq!(name, vm_out);
            assert!(
                note.is_none(),
                "Voicemeeter output failed to open: {note:?}"
            );
        }
        other => panic!("expected DeviceChanged, got {other:?}"),
    }

    // A 1.5 s tone gives plenty of time even with Voicemeeter's buffering.
    let tone = write_tone_wav(&fixture_dir().join("vm-chain-1500ms.wav"), 1.5, 523.0);
    peak.store(0, Ordering::Relaxed);
    h.play("vm-chain", &tone, false);
    h.expect_started(Duration::from_secs(3));
    std::thread::sleep(Duration::from_millis(900));
    let captured = f32::from_bits(peak.load(Ordering::Relaxed));
    println!("captured peak on Voicemeeter Out B1 while playing to '{vm_out}': {captured}");
    drop(stream);
    h.send(Command::StopAll);
    h.expect_ended(Duration::from_secs(3), Some(EndReason::Stopped));
    if captured <= 0.001 {
        println!(
            "skip assertion: nothing routed to B1; enable the B1 button on the Voicemeeter input strip"
        );
        return;
    }
    assert!(
        captured > 0.05,
        "Voicemeeter passed signal to B1 but too quiet: peak {captured}"
    );
}
