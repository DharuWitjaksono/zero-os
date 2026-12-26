//! Settings protocol contract for `zero-settings` (Stage 7d, app #3).
//!
//! Strictly bounded to 3 in-memory keys (`appearance`, `high_contrast`,
//! `reduced_motion`). Zero `unsafe`, no heap allocation, zero silent clamping:
//! every unknown key or out-of-range value fails closed.

use crate::{check_protocol_version, AbiError, ABI_PROTOCOL_VERSION, HIPC_MAX_INLINE_DATA};

/// Fixed wire size of `SettingsEntry` in bytes.
pub const SETTINGS_ENTRY_SIZE: usize = 8;

// Compile-time guard: `SettingsEntry` fits comfortably inside one HIPC inline zone.
const _: () = assert!(SETTINGS_ENTRY_SIZE <= HIPC_MAX_INLINE_DATA);

/// `zero-settings` HIPC command IDs (`0x7200` range, disjoint from monitor/term).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCmd {
    /// Read one setting entry (requires `Rights::READ`).
    Get = 0x7201,
    /// Write one setting entry (requires `Rights::READ | Rights::WRITE`).
    Set = 0x7202,
}

impl SettingsCmd {
    /// Fail-closed conversion from raw HIPC `cmd_id`.
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0x7201 => Some(Self::Get),
            0x7202 => Some(Self::Set),
            _ => None,
        }
    }
}

/// Locked Stage 7d setting keys (3 keys only; disk persistence is `[DEFER]`).
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKey {
    /// Shell visual theme (`0 = Light`, `1 = Dark`, `2 = Opaque`).
    Appearance = 1,
    /// Accessibility high-contrast toggle (`0 = off`, `1 = on`).
    HighContrast = 2,
    /// Accessibility reduced-motion toggle (`0 = off`, `1 = on`).
    ReducedMotion = 3,
}

impl SettingKey {
    /// Fail-closed conversion from wire `u16`.
    pub const fn from_raw(raw: u16) -> Option<Self> {
        match raw {
            1 => Some(Self::Appearance),
            2 => Some(Self::HighContrast),
            3 => Some(Self::ReducedMotion),
            _ => None,
        }
    }

    /// Strict value validation — never clamps.
    pub const fn validate_value(self, value: u8) -> Result<(), AbiError> {
        match self {
            Self::Appearance => {
                if value <= 2 {
                    Ok(())
                } else {
                    Err(AbiError::InvalidValue)
                }
            }
            Self::HighContrast | Self::ReducedMotion => {
                if value <= 1 {
                    Ok(())
                } else {
                    Err(AbiError::InvalidValue)
                }
            }
        }
    }
}

/// Valid values for `SettingKey::Appearance`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
    Light = 0,
    Dark = 1,
    Opaque = 2,
}

impl Appearance {
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Light),
            1 => Some(Self::Dark),
            2 => Some(Self::Opaque),
            _ => None,
        }
    }
}

/// Versioned 8-byte settings entry (`#[repr(C)]`, zero padding).
///
/// Layout:
/// - `[0..2]` `protocol_version` (`ABI_PROTOCOL_VERSION`)
/// - `[2..4]` `key` (`SettingKey`)
/// - `[4]`    `value` (strictly validated per `key`)
/// - `[5..8]` `reserved` (must be `[0, 0, 0]`)
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsEntry {
    pub protocol_version: u16,
    pub key: u16,
    pub value: u8,
    pub reserved: [u8; 3],
}

impl SettingsEntry {
    pub const fn new(key: SettingKey, value: u8) -> Self {
        Self {
            protocol_version: ABI_PROTOCOL_VERSION,
            key: key as u16,
            value,
            reserved: [0; 3],
        }
    }

    /// Validate version, reserved bytes, key ID, and value range (fail-closed).
    pub const fn validate(&self) -> Result<(SettingKey, u8), AbiError> {
        if let Err(e) = check_protocol_version(self.protocol_version) {
            return Err(e);
        }
        if self.reserved[0] != 0 || self.reserved[1] != 0 || self.reserved[2] != 0 {
            return Err(AbiError::ReservedNonZero);
        }
        let Some(key) = SettingKey::from_raw(self.key) else {
            return Err(AbiError::InvalidValue);
        };
        if let Err(e) = key.validate_value(self.value) {
            return Err(e);
        }
        Ok((key, self.value))
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<usize, AbiError> {
        self.validate()?;
        if out.len() < SETTINGS_ENTRY_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        out[0..2].copy_from_slice(&self.protocol_version.to_le_bytes());
        out[2..4].copy_from_slice(&self.key.to_le_bytes());
        out[4] = self.value;
        out[5..8].copy_from_slice(&self.reserved);
        Ok(SETTINGS_ENTRY_SIZE)
    }

    pub fn decode(input: &[u8]) -> Result<Self, AbiError> {
        if input.len() != SETTINGS_ENTRY_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        let entry = Self {
            protocol_version: u16::from_le_bytes([input[0], input[1]]),
            key: u16::from_le_bytes([input[2], input[3]]),
            value: input[4],
            reserved: [input[5], input[6], input[7]],
        };
        entry.validate()?;
        Ok(entry)
    }
}

const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(size_of::<SettingsEntry>() == SETTINGS_ENTRY_SIZE);
    assert!(offset_of!(SettingsEntry, protocol_version) == 0);
    assert!(offset_of!(SettingsEntry, key) == 2);
    assert!(offset_of!(SettingsEntry, value) == 4);
    assert!(offset_of!(SettingsEntry, reserved) == 5);
};
