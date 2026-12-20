//! Output device enumeration and lookup through cpal (WASAPI on Windows).
//! All functions here touch the OS audio stack, so they are only called from the audio worker
//! thread, never from the UI thread.

use cpal::traits::{DeviceTrait, HostTrait};
use cpal::Device;

/// Output device names in OS order, deduplicated. Names are the best-effort persisted identifier.
pub fn output_device_names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(devices) = cpal::default_host().output_devices() {
        for device in devices {
            if let Ok(name) = device.name() {
                push_unique(&mut names, &name);
            }
        }
    }
    names
}

/// Input (microphone / virtual cable recording endpoint) names in OS order, deduplicated.
pub fn input_device_names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if let Ok(devices) = cpal::default_host().input_devices() {
        for device in devices {
            if let Ok(name) = device.name() {
                push_unique(&mut names, &name);
            }
        }
    }
    names
}

/// True for outputs that are virtual audio cables (Voicemeeter, VB-CABLE, RustBoard's own
/// driver and similar): what is played to them shows up as a recording endpoint that other
/// apps can pick as a microphone.
pub fn is_virtual_output(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    [
        "rustboard virtual output",
        "voicemeeter",
        "cable input",
        "virtual cable",
        "vb-audio",
    ]
    .iter()
    .any(|key| lower.contains(key))
}

/// Picks the recording endpoint other apps should choose to receive what is played to `output`,
/// when `output` is a virtual cable. Returns `None` for physical outputs or when no matching
/// recording endpoint is enabled in Windows.
pub fn virtual_mic_for(output: &str, inputs: &[String]) -> Option<String> {
    if !is_virtual_output(output) {
        return None;
    }
    let find = |key: &str| {
        inputs
            .iter()
            .find(|input| input.to_ascii_lowercase().contains(key))
            .cloned()
    };
    let lower = output.to_ascii_lowercase();
    if lower.contains("rustboard") {
        find("rustboard input")
    } else if lower.contains("cable") {
        find("cable output").or_else(|| find("voicemeeter out b1"))
    } else {
        // Voicemeeter's B1 bus is the virtual output recording endpoint.
        find("voicemeeter out b1")
            .or_else(|| find("voicemeeter out b"))
            .or_else(|| find("cable output"))
    }
}

/// True for recording endpoints that are virtual cables (Voicemeeter outputs, CABLE Output,
/// RustBoard Input Device): feeding one of these back as the microphone input would create a
/// feedback loop.
pub fn is_virtual_mic(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    [
        "rustboard input",
        "voicemeeter out",
        "cable output",
        "virtual cable",
        "vb-audio",
    ]
    .iter()
    .any(|key| lower.contains(key))
}

/// Best installed virtual output to route RustBoard into, if any. Prefers RustBoard's own
/// driver, then Voicemeeter's main virtual input, then VB-CABLE, AUX, VAIO3 and extra inputs.
pub fn preferred_virtual_output(outputs: &[String]) -> Option<String> {
    let rank = |name: &str| -> u8 {
        let lower = name.to_ascii_lowercase();
        if lower.contains("rustboard virtual output") {
            0
        } else if lower.contains("voicemeeter input") {
            1
        } else if lower.contains("cable input") {
            2
        } else if lower.contains("voicemeeter aux") {
            3
        } else if lower.contains("voicemeeter vaio3") {
            4
        } else if lower.contains("voicemeeter in") {
            5
        } else {
            6
        }
    };
    outputs
        .iter()
        .filter(|name| is_virtual_output(name))
        .min_by_key(|name| rank(name))
        .cloned()
}

/// First real (non-virtual) microphone, preferring one Windows labels as "Microphone".
pub fn preferred_physical_input(inputs: &[String]) -> Option<String> {
    let physical: Vec<&String> = inputs.iter().filter(|n| !is_virtual_mic(n)).collect();
    physical
        .iter()
        .find(|n| n.to_ascii_lowercase().contains("microphone"))
        .or_else(|| physical.first())
        .map(|n| (*n).clone())
}

fn push_unique(names: &mut Vec<String>, raw: &str) {
    let name = raw.trim();
    if !name.is_empty() && !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        names.push(name.to_string());
    }
}

/// Sample rate and channel count of the system default output device's default configuration.
pub fn default_output_format() -> Option<(u32, u16)> {
    cpal::default_host()
        .default_output_device()
        .and_then(|device| device.default_output_config().ok())
        .map(|config| (config.sample_rate().0, config.channels()))
}

/// Name of the current system default output device, if one exists.
pub fn default_device_name() -> Option<String> {
    cpal::default_host()
        .default_output_device()
        .and_then(|d| d.name().ok())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
}

/// Finds an output device by its Windows display name (case-insensitive).
pub fn find_output_device(name: &str) -> Option<Device> {
    let wanted = name.trim();
    cpal::default_host().output_devices().ok()?.find(|d| {
        d.name()
            .map(|n| n.trim().eq_ignore_ascii_case(wanted))
            .unwrap_or(false)
    })
}

/// True when an output device with this name is currently present on the system.
pub fn device_is_available(name: &str) -> bool {
    let wanted = name.trim();
    output_device_names()
        .iter()
        .any(|n| n.eq_ignore_ascii_case(wanted))
}

/// Finds an input device by its Windows display name (case-insensitive).
pub fn find_input_device(name: &str) -> Option<Device> {
    let wanted = name.trim();
    cpal::default_host().input_devices().ok()?.find(|d| {
        d.name()
            .map(|n| n.trim().eq_ignore_ascii_case(wanted))
            .unwrap_or(false)
    })
}

/// True when an input device with this name is currently present on the system.
pub fn input_is_available(name: &str) -> bool {
    let wanted = name.trim();
    input_device_names()
        .iter()
        .any(|n| n.eq_ignore_ascii_case(wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inputs() -> Vec<String> {
        vec![
            "Voicemeeter Out A1 (VB-Audio Voicemeeter VAIO)".into(),
            "Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)".into(),
            "Microphone (YU7)".into(),
            "CABLE Output (VB-Audio Virtual Cable)".into(),
        ]
    }

    #[test]
    fn physical_outputs_are_not_virtual() {
        assert!(!is_virtual_output("Headphone (Realtek(R) Audio)"));
        assert!(!is_virtual_output("Speakers (YU7)"));
        assert!(!is_virtual_output(""));
    }

    #[test]
    fn virtual_outputs_map_to_their_recording_endpoint() {
        let inputs = inputs();
        let mut with_rustboard = inputs.clone();
        with_rustboard.push("RustBoard Input Device".to_string());
        assert_eq!(
            virtual_mic_for("RustBoard Virtual Output", &with_rustboard).as_deref(),
            Some("RustBoard Input Device")
        );
        assert_eq!(virtual_mic_for("RustBoard Virtual Output", &inputs), None);
        assert!(is_virtual_output("RustBoard Virtual Output"));
        assert!(is_virtual_mic("RustBoard Input Device"));
        assert_eq!(
            virtual_mic_for("Voicemeeter Input (VB-Audio Voicemeeter VAIO)", &inputs).as_deref(),
            Some("Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)")
        );
        assert_eq!(
            virtual_mic_for("Voicemeeter AUX Input (VB-Audio Voicemeeter VAIO)", &inputs)
                .as_deref(),
            Some("Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)")
        );
        assert_eq!(
            virtual_mic_for("CABLE Input (VB-Audio Virtual Cable)", &inputs).as_deref(),
            Some("CABLE Output (VB-Audio Virtual Cable)")
        );
        assert_eq!(
            virtual_mic_for("Headphone (Realtek(R) Audio)", &inputs),
            None
        );
    }

    #[test]
    fn missing_recording_endpoint_is_reported_as_none() {
        assert_eq!(
            virtual_mic_for("Voicemeeter Input (VB-Audio Voicemeeter VAIO)", &[]),
            None
        );
        let only_a = vec!["Voicemeeter Out A1 (VB-Audio Voicemeeter VAIO)".to_string()];
        assert_eq!(
            virtual_mic_for("Voicemeeter Input (VB-Audio Voicemeeter VAIO)", &only_a),
            None
        );
    }

    #[test]
    fn preferred_virtual_output_ranks_installed_devices() {
        let outputs = vec![
            "Headphone (Realtek(R) Audio)".to_string(),
            "Voicemeeter VAIO3 Input (VB-Audio Voicemeeter VAIO)".to_string(),
            "Voicemeeter AUX Input (VB-Audio Voicemeeter VAIO)".to_string(),
            "CABLE Input (VB-Audio Virtual Cable)".to_string(),
            "Voicemeeter Input (VB-Audio Voicemeeter VAIO)".to_string(),
            "Speakers (YU7)".to_string(),
        ];
        assert_eq!(
            preferred_virtual_output(&outputs).as_deref(),
            Some("Voicemeeter Input (VB-Audio Voicemeeter VAIO)")
        );
        let mut with_own_driver = outputs.clone();
        with_own_driver.push("RustBoard Virtual Output".to_string());
        assert_eq!(
            preferred_virtual_output(&with_own_driver).as_deref(),
            Some("RustBoard Virtual Output")
        );
        assert_eq!(
            preferred_virtual_output(&["RustBoard Virtual Output".to_string()]).as_deref(),
            Some("RustBoard Virtual Output")
        );
        assert_eq!(
            preferred_virtual_output(&outputs[..2]).as_deref(),
            Some("Voicemeeter VAIO3 Input (VB-Audio Voicemeeter VAIO)")
        );
        assert_eq!(
            preferred_virtual_output(&["CABLE Input (VB-Audio Virtual Cable)".to_string()])
                .as_deref(),
            Some("CABLE Input (VB-Audio Virtual Cable)")
        );
        let physical = [
            "Headphone (Realtek(R) Audio)".to_string(),
            "Speakers (YU7)".to_string(),
        ];
        assert_eq!(preferred_virtual_output(&physical), None);
        assert_eq!(preferred_virtual_output(&[]), None);
    }

    #[test]
    fn physical_input_pick_never_returns_a_virtual_cable() {
        let inputs = inputs();
        // Listing order here starts with virtual endpoints; the real mic must still win.
        assert_eq!(
            preferred_physical_input(&inputs).as_deref(),
            Some("Microphone (YU7)")
        );
        let virtual_only = vec![
            "Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)".to_string(),
            "CABLE Output (VB-Audio Virtual Cable)".to_string(),
            "RustBoard Input Device".to_string(),
        ];
        assert_eq!(preferred_physical_input(&virtual_only), None);
        assert_eq!(preferred_physical_input(&[]), None);
        assert!(is_virtual_mic(
            "Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)"
        ));
        assert!(is_virtual_mic("CABLE Output (VB-Audio Virtual Cable)"));
        assert!(is_virtual_mic("RustBoard Input Device"));
        assert!(!is_virtual_mic("Microphone (YU7)"));
    }
}
