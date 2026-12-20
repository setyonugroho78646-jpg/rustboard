//! Translation between persisted hotkey bindings, `global-hotkey` codes and egui keys.

use crate::models::HotkeyBinding;
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

/// Canonical key names that can be assigned to a sound.
/// Kept as an explicit table so unknown/newer key codes never deserialise into garbage.
pub const KEY_TABLE: &[(&str, Code)] = &[
    ("Digit0", Code::Digit0),
    ("Digit1", Code::Digit1),
    ("Digit2", Code::Digit2),
    ("Digit3", Code::Digit3),
    ("Digit4", Code::Digit4),
    ("Digit5", Code::Digit5),
    ("Digit6", Code::Digit6),
    ("Digit7", Code::Digit7),
    ("Digit8", Code::Digit8),
    ("Digit9", Code::Digit9),
    ("KeyA", Code::KeyA),
    ("KeyB", Code::KeyB),
    ("KeyC", Code::KeyC),
    ("KeyD", Code::KeyD),
    ("KeyE", Code::KeyE),
    ("KeyF", Code::KeyF),
    ("KeyG", Code::KeyG),
    ("KeyH", Code::KeyH),
    ("KeyI", Code::KeyI),
    ("KeyJ", Code::KeyJ),
    ("KeyK", Code::KeyK),
    ("KeyL", Code::KeyL),
    ("KeyM", Code::KeyM),
    ("KeyN", Code::KeyN),
    ("KeyO", Code::KeyO),
    ("KeyP", Code::KeyP),
    ("KeyQ", Code::KeyQ),
    ("KeyR", Code::KeyR),
    ("KeyS", Code::KeyS),
    ("KeyT", Code::KeyT),
    ("KeyU", Code::KeyU),
    ("KeyV", Code::KeyV),
    ("KeyW", Code::KeyW),
    ("KeyX", Code::KeyX),
    ("KeyY", Code::KeyY),
    ("KeyZ", Code::KeyZ),
    ("F1", Code::F1),
    ("F2", Code::F2),
    ("F3", Code::F3),
    ("F4", Code::F4),
    ("F5", Code::F5),
    ("F6", Code::F6),
    ("F7", Code::F7),
    ("F8", Code::F8),
    ("F9", Code::F9),
    ("F10", Code::F10),
    ("F11", Code::F11),
    ("F12", Code::F12),
    ("F13", Code::F13),
    ("F14", Code::F14),
    ("F15", Code::F15),
    ("F16", Code::F16),
    ("F17", Code::F17),
    ("F18", Code::F18),
    ("F19", Code::F19),
    ("F20", Code::F20),
    ("F21", Code::F21),
    ("F22", Code::F22),
    ("F23", Code::F23),
    ("F24", Code::F24),
    ("Numpad0", Code::Numpad0),
    ("Numpad1", Code::Numpad1),
    ("Numpad2", Code::Numpad2),
    ("Numpad3", Code::Numpad3),
    ("Numpad4", Code::Numpad4),
    ("Numpad5", Code::Numpad5),
    ("Numpad6", Code::Numpad6),
    ("Numpad7", Code::Numpad7),
    ("Numpad8", Code::Numpad8),
    ("Numpad9", Code::Numpad9),
    ("NumpadAdd", Code::NumpadAdd),
    ("NumpadSubtract", Code::NumpadSubtract),
    ("NumpadMultiply", Code::NumpadMultiply),
    ("NumpadDivide", Code::NumpadDivide),
    ("NumpadDecimal", Code::NumpadDecimal),
    ("NumpadEnter", Code::NumpadEnter),
    ("Space", Code::Space),
    ("Enter", Code::Enter),
    ("Tab", Code::Tab),
    ("Backspace", Code::Backspace),
    ("Escape", Code::Escape),
    ("Insert", Code::Insert),
    ("Delete", Code::Delete),
    ("Home", Code::Home),
    ("End", Code::End),
    ("PageUp", Code::PageUp),
    ("PageDown", Code::PageDown),
    ("ArrowUp", Code::ArrowUp),
    ("ArrowDown", Code::ArrowDown),
    ("ArrowLeft", Code::ArrowLeft),
    ("ArrowRight", Code::ArrowRight),
    ("Minus", Code::Minus),
    ("Equal", Code::Equal),
    ("BracketLeft", Code::BracketLeft),
    ("BracketRight", Code::BracketRight),
    ("Backslash", Code::Backslash),
    ("Semicolon", Code::Semicolon),
    ("Quote", Code::Quote),
    ("Backquote", Code::Backquote),
    ("Comma", Code::Comma),
    ("Period", Code::Period),
    ("Slash", Code::Slash),
    ("PrintScreen", Code::PrintScreen),
    ("ScrollLock", Code::ScrollLock),
    ("Pause", Code::Pause),
];

pub fn code_for(name: &str) -> Option<Code> {
    KEY_TABLE.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

pub fn name_for(code: Code) -> Option<&'static str> {
    KEY_TABLE.iter().find(|(_, c)| *c == code).map(|(n, _)| *n)
}

fn is_function_key(name: &str) -> bool {
    name.starts_with('F') && name.len() >= 2 && name[1..].chars().all(|c| c.is_ascii_digit())
}

/// A binding is allowed if it has a modifier, or is a bare function key (F1..F24).
/// Other bare keys would swallow normal typing system-wide.
pub fn validate_binding(binding: &HotkeyBinding) -> Result<(), String> {
    if code_for(&binding.key).is_none() {
        return Err(format!(
            "Key '{}' is not supported for global shortcuts.",
            binding.key
        ));
    }
    let has_modifier = binding.ctrl || binding.alt || binding.shift || binding.super_key;
    if !has_modifier && !is_function_key(&binding.key) {
        return Err(
            "Add at least one modifier (Ctrl, Alt, Shift or Win). Only F1-F24 can be used alone."
                .into(),
        );
    }
    Ok(())
}

/// Converts a persisted binding into a `global-hotkey` hotkey, if the key is supported.
pub fn to_hotkey(binding: &HotkeyBinding) -> Option<HotKey> {
    let code = code_for(&binding.key)?;
    let mut modifiers = Modifiers::empty();
    if binding.ctrl {
        modifiers |= Modifiers::CONTROL;
    }
    if binding.alt {
        modifiers |= Modifiers::ALT;
    }
    if binding.shift {
        modifiers |= Modifiers::SHIFT;
    }
    if binding.super_key {
        modifiers |= Modifiers::SUPER;
    }
    let modifiers = if modifiers.is_empty() {
        None
    } else {
        Some(modifiers)
    };
    Some(HotKey::new(modifiers, code))
}

/// Maps an egui key press to a canonical key name for shortcut capture.
pub fn from_egui_key(key: egui::Key) -> Option<&'static str> {
    use egui::Key as K;
    Some(match key {
        K::Num0 => "Digit0",
        K::Num1 => "Digit1",
        K::Num2 => "Digit2",
        K::Num3 => "Digit3",
        K::Num4 => "Digit4",
        K::Num5 => "Digit5",
        K::Num6 => "Digit6",
        K::Num7 => "Digit7",
        K::Num8 => "Digit8",
        K::Num9 => "Digit9",
        K::A => "KeyA",
        K::B => "KeyB",
        K::C => "KeyC",
        K::D => "KeyD",
        K::E => "KeyE",
        K::F => "KeyF",
        K::G => "KeyG",
        K::H => "KeyH",
        K::I => "KeyI",
        K::J => "KeyJ",
        K::K => "KeyK",
        K::L => "KeyL",
        K::M => "KeyM",
        K::N => "KeyN",
        K::O => "KeyO",
        K::P => "KeyP",
        K::Q => "KeyQ",
        K::R => "KeyR",
        K::S => "KeyS",
        K::T => "KeyT",
        K::U => "KeyU",
        K::V => "KeyV",
        K::W => "KeyW",
        K::X => "KeyX",
        K::Y => "KeyY",
        K::Z => "KeyZ",
        K::F1 => "F1",
        K::F2 => "F2",
        K::F3 => "F3",
        K::F4 => "F4",
        K::F5 => "F5",
        K::F6 => "F6",
        K::F7 => "F7",
        K::F8 => "F8",
        K::F9 => "F9",
        K::F10 => "F10",
        K::F11 => "F11",
        K::F12 => "F12",
        K::F13 => "F13",
        K::F14 => "F14",
        K::F15 => "F15",
        K::F16 => "F16",
        K::F17 => "F17",
        K::F18 => "F18",
        K::F19 => "F19",
        K::F20 => "F20",
        K::F21 => "F21",
        K::F22 => "F22",
        K::F23 => "F23",
        K::F24 => "F24",
        K::Space => "Space",
        K::Enter => "Enter",
        K::Tab => "Tab",
        K::Backspace => "Backspace",
        K::Escape => "Escape",
        K::Insert => "Insert",
        K::Delete => "Delete",
        K::Home => "Home",
        K::End => "End",
        K::PageUp => "PageUp",
        K::PageDown => "PageDown",
        K::ArrowUp => "ArrowUp",
        K::ArrowDown => "ArrowDown",
        K::ArrowLeft => "ArrowLeft",
        K::ArrowRight => "ArrowRight",
        K::Minus => "Minus",
        K::Equals => "Equal",
        K::OpenBracket => "BracketLeft",
        K::CloseBracket => "BracketRight",
        K::Backslash => "Backslash",
        K::Semicolon => "Semicolon",
        K::Quote => "Quote",
        K::Backtick => "Backquote",
        K::Comma => "Comma",
        K::Period => "Period",
        K::Slash => "Slash",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(key: &str, ctrl: bool, alt: bool, shift: bool) -> HotkeyBinding {
        HotkeyBinding {
            ctrl,
            alt,
            shift,
            super_key: false,
            key: key.into(),
        }
    }

    #[test]
    fn table_has_no_duplicate_names_or_codes() {
        for (i, (name, code)) in KEY_TABLE.iter().enumerate() {
            for (other_name, other_code) in &KEY_TABLE[i + 1..] {
                assert_ne!(name, other_name);
                assert_ne!(code, other_code);
            }
            assert_eq!(code_for(name), Some(*code));
            assert_eq!(name_for(*code), Some(*name));
        }
    }

    #[test]
    fn bare_letters_need_modifiers_but_function_keys_do_not() {
        assert!(validate_binding(&binding("KeyA", false, false, false)).is_err());
        assert!(validate_binding(&binding("Digit1", false, false, false)).is_err());
        assert!(validate_binding(&binding("KeyA", true, false, false)).is_ok());
        assert!(validate_binding(&binding("F5", false, false, false)).is_ok());
        assert!(validate_binding(&binding("Nope", true, false, false)).is_err());
    }

    #[test]
    fn to_hotkey_roundtrips_common_bindings() {
        let hk = to_hotkey(&binding("Digit1", true, true, false)).expect("valid hotkey");
        assert!(hk.matches(Modifiers::CONTROL | Modifiers::ALT, Code::Digit1));
        let bare = to_hotkey(&binding("F7", false, false, false)).expect("valid hotkey");
        assert!(bare.matches(Modifiers::empty(), Code::F7));
        assert!(to_hotkey(&binding("Bogus", true, false, false)).is_none());
    }

    #[test]
    fn egui_keys_map_into_table() {
        for key in [
            egui::Key::A,
            egui::Key::Num1,
            egui::Key::F9,
            egui::Key::OpenBracket,
        ] {
            let name = from_egui_key(key).expect("mapped");
            assert!(code_for(name).is_some(), "{name} missing from table");
        }
    }
}
