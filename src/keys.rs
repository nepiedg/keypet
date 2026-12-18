//! Physical key identifiers, labels and the compact 60% keyboard layout.
//!
//! `Keycode` stores a Windows virtual-key code. That makes the event thread
//! cheap: the low-level keyboard hook receives the code directly, without
//! polling all 256 virtual keys.

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct Keycode(pub u16);

#[allow(dead_code, non_upper_case_globals)]
impl Keycode {
    pub const A: Self = Self(0x41);
    pub const B: Self = Self(0x42);
    pub const C: Self = Self(0x43);
    pub const D: Self = Self(0x44);
    pub const E: Self = Self(0x45);
    pub const F: Self = Self(0x46);
    pub const G: Self = Self(0x47);
    pub const H: Self = Self(0x48);
    pub const I: Self = Self(0x49);
    pub const J: Self = Self(0x4A);
    pub const K: Self = Self(0x4B);
    pub const L: Self = Self(0x4C);
    pub const M: Self = Self(0x4D);
    pub const N: Self = Self(0x4E);
    pub const O: Self = Self(0x4F);
    pub const P: Self = Self(0x50);
    pub const Q: Self = Self(0x51);
    pub const R: Self = Self(0x52);
    pub const S: Self = Self(0x53);
    pub const T: Self = Self(0x54);
    pub const U: Self = Self(0x55);
    pub const V: Self = Self(0x56);
    pub const W: Self = Self(0x57);
    pub const X: Self = Self(0x58);
    pub const Y: Self = Self(0x59);
    pub const Z: Self = Self(0x5A);

    pub const Key0: Self = Self(0x30);
    pub const Key1: Self = Self(0x31);
    pub const Key2: Self = Self(0x32);
    pub const Key3: Self = Self(0x33);
    pub const Key4: Self = Self(0x34);
    pub const Key5: Self = Self(0x35);
    pub const Key6: Self = Self(0x36);
    pub const Key7: Self = Self(0x37);
    pub const Key8: Self = Self(0x38);
    pub const Key9: Self = Self(0x39);

    pub const F1: Self = Self(0x70);
    pub const F2: Self = Self(0x71);
    pub const F3: Self = Self(0x72);
    pub const F4: Self = Self(0x73);
    pub const F5: Self = Self(0x74);
    pub const F6: Self = Self(0x75);
    pub const F7: Self = Self(0x76);
    pub const F8: Self = Self(0x77);
    pub const F9: Self = Self(0x78);
    pub const F10: Self = Self(0x79);
    pub const F11: Self = Self(0x7A);
    pub const F12: Self = Self(0x7B);
    pub const F13: Self = Self(0x7C);
    pub const F14: Self = Self(0x7D);
    pub const F15: Self = Self(0x7E);
    pub const F16: Self = Self(0x7F);
    pub const F17: Self = Self(0x80);
    pub const F18: Self = Self(0x81);
    pub const F19: Self = Self(0x82);
    pub const F20: Self = Self(0x83);
    pub const F21: Self = Self(0x84);
    pub const F22: Self = Self(0x85);
    pub const F23: Self = Self(0x86);
    pub const F24: Self = Self(0x87);

    pub const Escape: Self = Self(0x1B);
    pub const Space: Self = Self(0x20);
    pub const Enter: Self = Self(0x0D);
    pub const NumpadEnter: Self = Self(0x0D);
    pub const Backspace: Self = Self(0x08);
    pub const CapsLock: Self = Self(0x14);
    pub const Tab: Self = Self(0x09);
    pub const Up: Self = Self(0x26);
    pub const Down: Self = Self(0x28);
    pub const Left: Self = Self(0x25);
    pub const Right: Self = Self(0x27);
    pub const Home: Self = Self(0x24);
    pub const End: Self = Self(0x23);
    pub const PageUp: Self = Self(0x21);
    pub const PageDown: Self = Self(0x22);
    pub const Insert: Self = Self(0x2D);
    pub const Delete: Self = Self(0x2E);
    pub const PrintScreen: Self = Self(0x2C);
    pub const ScrollLock: Self = Self(0x91);
    pub const Pause: Self = Self(0x13);

    pub const LControl: Self = Self(0xA2);
    pub const RControl: Self = Self(0xA3);
    pub const LShift: Self = Self(0xA0);
    pub const RShift: Self = Self(0xA1);
    pub const LAlt: Self = Self(0xA4);
    pub const RAlt: Self = Self(0xA5);
    pub const LMeta: Self = Self(0x5B);
    pub const RMeta: Self = Self(0x5C);
    // macOS-style aliases use unmistakable codes; on Windows these names are
    // only reachable through explicit configuration/simulation.
    pub const Command: Self = Self(0x5B);
    pub const RCommand: Self = Self(0x5C);
    pub const LOption: Self = Self(0xE1);
    pub const ROption: Self = Self(0xE2);

    pub const Numpad0: Self = Self(0x60);
    pub const Numpad1: Self = Self(0x61);
    pub const Numpad2: Self = Self(0x62);
    pub const Numpad3: Self = Self(0x63);
    pub const Numpad4: Self = Self(0x64);
    pub const Numpad5: Self = Self(0x65);
    pub const Numpad6: Self = Self(0x66);
    pub const Numpad7: Self = Self(0x67);
    pub const Numpad8: Self = Self(0x68);
    pub const Numpad9: Self = Self(0x69);
    pub const NumpadSubtract: Self = Self(0x6D);
    pub const NumpadAdd: Self = Self(0x6B);
    pub const NumpadDivide: Self = Self(0x6F);
    pub const NumpadMultiply: Self = Self(0x6A);
    pub const NumpadEquals: Self = Self(0x0C);
    pub const NumpadDecimal: Self = Self(0x6E);

    pub const Grave: Self = Self(0xC0);
    pub const Minus: Self = Self(0xBD);
    pub const Equal: Self = Self(0xBB);
    pub const LeftBracket: Self = Self(0xDB);
    pub const RightBracket: Self = Self(0xDD);
    pub const BackSlash: Self = Self(0xDC);
    pub const Semicolon: Self = Self(0xBA);
    pub const Apostrophe: Self = Self(0xDE);
    pub const Comma: Self = Self(0xBC);
    pub const Dot: Self = Self(0xBE);
    pub const Slash: Self = Self(0xBF);

    pub fn from_vk(vk: u16) -> Self {
        // Low-level hooks receive left/right modifier virtual keys. Normalize
        // the generic ones just in case a synthetic event uses them.
        match vk {
            0x10 => Self::LShift,
            0x11 => Self::LControl,
            0x12 => Self::LAlt,
            other => Self(other),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KeyDef {
    pub code: Option<Keycode>,
    pub label: &'static str,
    /// Width in keyboard units. Every row is exactly 15 units wide.
    pub width: f32,
}

const fn k(code: Keycode, label: &'static str, width: f32) -> KeyDef {
    KeyDef {
        code: Some(code),
        label,
        width,
    }
}

const fn decor(label: &'static str, width: f32) -> KeyDef {
    KeyDef {
        code: None,
        label,
        width,
    }
}

pub const ROWS: [&[KeyDef]; 5] = [
    &[
        k(Keycode::Escape, "Esc", 1.25),
        k(Keycode::Key1, "1", 1.0),
        k(Keycode::Key2, "2", 1.0),
        k(Keycode::Key3, "3", 1.0),
        k(Keycode::Key4, "4", 1.0),
        k(Keycode::Key5, "5", 1.0),
        k(Keycode::Key6, "6", 1.0),
        k(Keycode::Key7, "7", 1.0),
        k(Keycode::Key8, "8", 1.0),
        k(Keycode::Key9, "9", 1.0),
        k(Keycode::Key0, "0", 1.0),
        k(Keycode::Minus, "-", 1.0),
        k(Keycode::Equal, "=", 1.0),
        k(Keycode::Backspace, "Back", 1.75),
    ],
    &[
        k(Keycode::Tab, "Tab", 1.5),
        k(Keycode::Q, "Q", 1.0),
        k(Keycode::W, "W", 1.0),
        k(Keycode::E, "E", 1.0),
        k(Keycode::R, "R", 1.0),
        k(Keycode::T, "T", 1.0),
        k(Keycode::Y, "Y", 1.0),
        k(Keycode::U, "U", 1.0),
        k(Keycode::I, "I", 1.0),
        k(Keycode::O, "O", 1.0),
        k(Keycode::P, "P", 1.0),
        k(Keycode::LeftBracket, "[", 1.0),
        k(Keycode::RightBracket, "]", 1.0),
        k(Keycode::BackSlash, "\\", 1.5),
    ],
    &[
        k(Keycode::CapsLock, "Caps", 1.75),
        k(Keycode::A, "A", 1.0),
        k(Keycode::S, "S", 1.0),
        k(Keycode::D, "D", 1.0),
        k(Keycode::F, "F", 1.0),
        k(Keycode::G, "G", 1.0),
        k(Keycode::H, "H", 1.0),
        k(Keycode::J, "J", 1.0),
        k(Keycode::K, "K", 1.0),
        k(Keycode::L, "L", 1.0),
        k(Keycode::Semicolon, ";", 1.0),
        k(Keycode::Apostrophe, "'", 1.0),
        k(Keycode::Enter, "Enter", 2.25),
    ],
    &[
        k(Keycode::LShift, "Shift", 2.25),
        k(Keycode::Z, "Z", 1.0),
        k(Keycode::X, "X", 1.0),
        k(Keycode::C, "C", 1.0),
        k(Keycode::V, "V", 1.0),
        k(Keycode::B, "B", 1.0),
        k(Keycode::N, "N", 1.0),
        k(Keycode::M, "M", 1.0),
        k(Keycode::Comma, ",", 1.0),
        k(Keycode::Dot, ".", 1.0),
        k(Keycode::Slash, "/", 1.0),
        k(Keycode::RShift, "Shift", 2.75),
    ],
    &[
        k(Keycode::LControl, "Ctrl", 1.25),
        k(Keycode::LMeta, "Win", 1.25),
        k(Keycode::LAlt, "Alt", 1.25),
        k(Keycode::Space, "space", 6.25),
        k(Keycode::RAlt, "Alt", 1.25),
        k(Keycode::RMeta, "Win", 1.25),
        decor("Menu", 1.25),
        k(Keycode::RControl, "Ctrl", 1.25),
    ],
];

const LETTERS: [&str; 26] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S",
    "T", "U", "V", "W", "X", "Y", "Z",
];
const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
const FKEYS: [&str; 24] = [
    "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14", "F15",
    "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
];

/// Human-readable name for keys that may not be present on the 60% key map.
pub fn friendly_name(key: Keycode) -> &'static str {
    let vk = key.0;
    if (0x41..=0x5A).contains(&vk) {
        return LETTERS[(vk - 0x41) as usize];
    }
    if (0x30..=0x39).contains(&vk) {
        return DIGITS[(vk - 0x30) as usize];
    }
    if (0x70..=0x87).contains(&vk) {
        return FKEYS[(vk - 0x70) as usize];
    }
    match vk {
        0x1B => "Esc",
        0x20 => "Space",
        0xA2 => "LCtrl",
        0xA3 => "RCtrl",
        0xA0 => "LShift",
        0xA1 => "RShift",
        0xA4 | 0xE1 => "LAlt",
        0xA5 | 0xE2 => "RAlt",
        0x5B => "LWin",
        0x5C => "RWin",
        0x0D => "Enter",
        0x26 => "Up",
        0x28 => "Down",
        0x25 => "Left",
        0x27 => "Right",
        0x08 => "Backspace",
        0x14 => "Caps Lock",
        0x09 => "Tab",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x2D => "Insert",
        0x2E => "Delete",
        0x2C => "Print",
        0x91 => "Scroll",
        0x13 => "Pause",
        0x60 => "Num 0",
        0x61 => "Num 1",
        0x62 => "Num 2",
        0x63 => "Num 3",
        0x64 => "Num 4",
        0x65 => "Num 5",
        0x66 => "Num 6",
        0x67 => "Num 7",
        0x68 => "Num 8",
        0x69 => "Num 9",
        0x6D => "Num -",
        0x6B => "Num +",
        0x6F => "Num /",
        0x6A => "Num *",
        0x0C => "Num =",
        0x6E => "Num .",
        0xC0 => "`",
        0xBD => "-",
        0xBB => "=",
        0xDB => "[",
        0xDD => "]",
        0xDC => "\\",
        0xBA => ";",
        0xDE => "'",
        0xBC => ",",
        0xBE => ".",
        0xBF => "/",
        _ => "Key",
    }
}

pub fn is_modifier(key: Keycode) -> bool {
    matches!(key.0, 0xA0..=0xA5 | 0x5B | 0x5C | 0xE1 | 0xE2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_fifteen_units_wide() {
        for (index, row) in ROWS.iter().enumerate() {
            let total: f32 = row.iter().map(|key| key.width).sum();
            assert!((total - 15.0).abs() < 0.001, "row {index} is {total}");
        }
    }

    #[test]
    fn all_display_names_are_non_empty() {
        for row in ROWS {
            for key in row {
                assert!(!key.label.is_empty());
            }
        }
    }

    #[test]
    fn friendly_names_cover_letters_digits_and_specials() {
        assert_eq!(friendly_name(Keycode::A), "A");
        assert_eq!(friendly_name(Keycode::Key7), "7");
        assert_eq!(friendly_name(Keycode::Space), "Space");
        assert_eq!(friendly_name(Keycode::LShift), "LShift");
    }
}
