//! Minimal `#![no_std]` PS/2 Scancode Set 1 decoder for Stage 6 keyboard navigation.
//! Translates raw i8042 bytes into `ShellKey` / `OobeKey` without heap allocation.

use crate::oobe::OobeKey;

/// Semantic keyboard events used by `ShellState`, `OverviewModel`, and `OobeState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKey {
    Tab,
    ShiftTab,
    Enter,
    Space,
    Escape,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    ContextMenu,
    Character(u8),
    Backspace,
}

impl ShellKey {
    /// Convert a shell key into an `OobeKey` when navigating the 4-step OOBE flow.
    pub const fn to_oobe_key(self) -> Option<OobeKey> {
        match self {
            Self::Tab => Some(OobeKey::Tab),
            Self::ShiftTab => Some(OobeKey::ShiftTab),
            Self::Enter => Some(OobeKey::Enter),
            Self::Space => Some(OobeKey::Space),
            Self::Escape => Some(OobeKey::Escape),
            Self::Character(byte) => Some(OobeKey::Character(byte)),
            Self::Backspace => Some(OobeKey::Backspace),
            Self::ArrowUp => Some(OobeKey::ArrowUp),
            Self::ArrowDown => Some(OobeKey::ArrowDown),
            _ => None,
        }
    }
}

/// Stateful decoder for PS/2 Scancode Set 1 (handles Shift modifiers and `0xE0` prefix).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Set1Decoder {
    extended: bool,
    left_shift: bool,
    right_shift: bool,
}

impl Set1Decoder {
    pub const fn new() -> Self {
        Self {
            extended: false,
            left_shift: false,
            right_shift: false,
        }
    }

    pub const fn shift_held(&self) -> bool {
        self.left_shift || self.right_shift
    }

    /// Feed a single raw byte from i8042 data port `0x60`.
    /// Returns `Some(ShellKey)` on recognized key-press (make) codes only.
    pub fn push_byte(&mut self, byte: u8) -> Option<ShellKey> {
        if byte == 0xE0 {
            self.extended = true;
            return None;
        }

        let is_release = (byte & 0x80) != 0;
        let code = byte & 0x7F;
        let ext = self.extended;
        self.extended = false;

        if !ext {
            match code {
                0x2A => {
                    self.left_shift = !is_release;
                    return None;
                }
                0x36 => {
                    self.right_shift = !is_release;
                    return None;
                }
                _ => {}
            }
        }

        if is_release {
            return None;
        }

        if ext {
            match code {
                0x48 => Some(ShellKey::ArrowUp),
                0x4B => Some(ShellKey::ArrowLeft),
                0x4D => Some(ShellKey::ArrowRight),
                0x50 => Some(ShellKey::ArrowDown),
                0x47 => Some(ShellKey::Home),
                0x4F => Some(ShellKey::End),
                0x5D => Some(ShellKey::ContextMenu),
                _ => None,
            }
        } else {
            match code {
                0x01 => Some(ShellKey::Escape),
                0x0E => Some(ShellKey::Backspace),
                0x0F => {
                    if self.shift_held() {
                        Some(ShellKey::ShiftTab)
                    } else {
                        Some(ShellKey::Tab)
                    }
                }
                0x1C => Some(ShellKey::Enter),
                0x39 => Some(ShellKey::Space),
                0x44 if self.shift_held() => Some(ShellKey::ContextMenu),
                _ => decode_printable_key(code, self.shift_held()).map(ShellKey::Character),
            }
        }
    }
}

fn decode_printable_key(code: u8, shifted: bool) -> Option<u8> {
    let (plain, upper) = match code {
        0x02 => (b'1', b'!'),
        0x03 => (b'2', b'@'),
        0x04 => (b'3', b'#'),
        0x05 => (b'4', b'$'),
        0x06 => (b'5', b'%'),
        0x07 => (b'6', b'^'),
        0x08 => (b'7', b'&'),
        0x09 => (b'8', b'*'),
        0x0A => (b'9', b'('),
        0x0B => (b'0', b')'),
        0x10 => (b'q', b'Q'),
        0x11 => (b'w', b'W'),
        0x12 => (b'e', b'E'),
        0x13 => (b'r', b'R'),
        0x14 => (b't', b'T'),
        0x15 => (b'y', b'Y'),
        0x16 => (b'u', b'U'),
        0x17 => (b'i', b'I'),
        0x18 => (b'o', b'O'),
        0x19 => (b'p', b'P'),
        0x1E => (b'a', b'A'),
        0x1F => (b's', b'S'),
        0x20 => (b'd', b'D'),
        0x21 => (b'f', b'F'),
        0x22 => (b'g', b'G'),
        0x23 => (b'h', b'H'),
        0x24 => (b'j', b'J'),
        0x25 => (b'k', b'K'),
        0x26 => (b'l', b'L'),
        0x2C => (b'z', b'Z'),
        0x2D => (b'x', b'X'),
        0x2E => (b'c', b'C'),
        0x2F => (b'v', b'V'),
        0x30 => (b'b', b'B'),
        0x31 => (b'n', b'N'),
        0x32 => (b'm', b'M'),
        _ => return None,
    };
    Some(if shifted { upper } else { plain })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oobe::{OobeState, OobeStep, OobeTransition};

    #[test]
    fn decodes_basic_oobe_keys_and_ignores_releases() {
        let mut dec = Set1Decoder::new();
        assert_eq!(dec.push_byte(0x0F), Some(ShellKey::Tab));
        assert_eq!(dec.push_byte(0x8F), None); // Tab release
        assert_eq!(dec.push_byte(0x1C), Some(ShellKey::Enter));
        assert_eq!(dec.push_byte(0x39), Some(ShellKey::Space));
        assert_eq!(dec.push_byte(0x01), Some(ShellKey::Escape));
        assert_eq!(dec.push_byte(0x1E), Some(ShellKey::Character(b'a')));
        assert_eq!(dec.push_byte(0x0E), Some(ShellKey::Backspace));
        assert_eq!(dec.push_byte(0x9E), None); // A release

        // End-to-end decoder -> OobeState transition check.
        let mut oobe = OobeState::new();
        let ev = dec.push_byte(0x1C).unwrap().to_oobe_key().unwrap();
        assert_eq!(
            oobe.handle_key(ev),
            OobeTransition::StepChanged {
                step: OobeStep::DisplayScaling
            }
        );
    }

    #[test]
    fn decodes_shift_tab_and_shift_f10_context_menu() {
        let mut dec = Set1Decoder::new();
        assert_eq!(dec.push_byte(0x2A), None); // Left Shift down
        assert!(dec.shift_held());
        assert_eq!(dec.push_byte(0x0F), Some(ShellKey::ShiftTab));
        assert_eq!(dec.push_byte(0x44), Some(ShellKey::ContextMenu));
        assert_eq!(dec.push_byte(0xAA), None); // Left Shift up
        assert!(!dec.shift_held());
        assert_eq!(dec.push_byte(0x44), None); // bare F10 ignored
        assert_eq!(dec.push_byte(0x0F), Some(ShellKey::Tab));
        assert_eq!(dec.push_byte(0x2A), None); // Left Shift down
        assert_eq!(dec.push_byte(0x1E), Some(ShellKey::Character(b'A')));
        assert_eq!(dec.push_byte(0xAA), None);
        assert_eq!(dec.push_byte(0x1E), Some(ShellKey::Character(b'a')));
    }

    #[test]
    fn decodes_extended_arrows_home_end_and_menu_key() {
        let mut dec = Set1Decoder::new();
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0x48), Some(ShellKey::ArrowUp));
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0x4B), Some(ShellKey::ArrowLeft));
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0x4D), Some(ShellKey::ArrowRight));
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0x50), Some(ShellKey::ArrowDown));
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0x47), Some(ShellKey::Home));
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0x4F), Some(ShellKey::End));
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0x5D), Some(ShellKey::ContextMenu));
        assert_eq!(dec.push_byte(0xE0), None);
        assert_eq!(dec.push_byte(0xC8), None); // ArrowUp release
    }
}
