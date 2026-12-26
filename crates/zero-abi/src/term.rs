//! Terminal protocol contract for `zero-term` (Stage 7d).
//!
//! Single source-of-truth command IDs, status codes, and `#[repr(C)]` reply
//! wire format shared between shell/client callers and `zero-term`.
//! Zero `unsafe`, no heap allocation, fail-closed validation.

use crate::{check_protocol_version, AbiError, ABI_PROTOCOL_VERSION, HIPC_MAX_INLINE_DATA};

/// Maximum single command/output line length carried inline in `HIPC`.
pub const TERM_MAX_LINE_BYTES: usize = 128;

/// Fixed wire size of `TermReply` in bytes.
pub const TERM_REPLY_SIZE: usize = 16;

// Compile-time guard: `TermReply` + max line payload must fit inside one HIPC inline zone.
const _: () = assert!(TERM_REPLY_SIZE + TERM_MAX_LINE_BYTES <= HIPC_MAX_INLINE_DATA);

/// `zero-term` HIPC command IDs (`0x7100` range, disjoint from `MonitorCmd`).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermCmd {
    /// Submit a single printable ASCII line to the local command parser.
    SubmitLine = 0x7101,
    /// Clear the local terminal scrollback buffer.
    ClearBuffer = 0x7102,
    /// Query the number of stored scrollback lines (`u32` little-endian).
    ReadLineCount = 0x7103,
}

impl TermCmd {
    /// Fail-closed conversion from raw HIPC `cmd_id`.
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0x7101 => Some(Self::SubmitLine),
            0x7102 => Some(Self::ClearBuffer),
            0x7103 => Some(Self::ReadLineCount),
            _ => None,
        }
    }
}

/// Canonical status codes returned in `TermReply::status`.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermStatus {
    Ok = 0,
    EmptyInput = 1,
    UnknownCommand = 2,
    Cleared = 3,
    Help = 4,
    Version = 5,
}

impl TermStatus {
    /// Fail-closed conversion from wire `u32`.
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0 => Some(Self::Ok),
            1 => Some(Self::EmptyInput),
            2 => Some(Self::UnknownCommand),
            3 => Some(Self::Cleared),
            4 => Some(Self::Help),
            5 => Some(Self::Version),
            _ => None,
        }
    }
}

/// Validate a single terminal input line (printable ASCII `0x20..=0x7E`, bounded length).
pub const fn validate_line_bytes(bytes: &[u8]) -> Result<(), AbiError> {
    if bytes.is_empty() {
        return Err(AbiError::ZeroLength);
    }
    if bytes.len() > TERM_MAX_LINE_BYTES {
        return Err(AbiError::DataTooLarge);
    }
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b < 0x20 || b > 0x7E {
            return Err(AbiError::InvalidValue);
        }
        i += 1;
    }
    Ok(())
}

/// Versioned 16-byte terminal reply header (`#[repr(C)]`, zero padding).
///
/// Layout:
/// - `[0..2]`   `protocol_version` (`ABI_PROTOCOL_VERSION`)
/// - `[2..4]`   `reserved` (must be `0`)
/// - `[4..8]`   `status` (`TermStatus`)
/// - `[8..12]`  `line_count`
/// - `[12..16]` `output_len` (must be `<= TERM_MAX_LINE_BYTES`)
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermReply {
    pub protocol_version: u16,
    pub reserved: u16,
    pub status: u32,
    pub line_count: u32,
    pub output_len: u32,
}

impl TermReply {
    pub const fn new(status: TermStatus, line_count: u32, output_len: u32) -> Self {
        Self {
            protocol_version: ABI_PROTOCOL_VERSION,
            reserved: 0,
            status: status as u32,
            line_count,
            output_len,
        }
    }

    pub const fn validate(&self) -> Result<(), AbiError> {
        if let Err(e) = check_protocol_version(self.protocol_version) {
            return Err(e);
        }
        if self.reserved != 0 {
            return Err(AbiError::ReservedNonZero);
        }
        if TermStatus::from_raw(self.status).is_none() {
            return Err(AbiError::InvalidValue);
        }
        if self.output_len as usize > TERM_MAX_LINE_BYTES {
            return Err(AbiError::DataTooLarge);
        }
        Ok(())
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<usize, AbiError> {
        self.validate()?;
        if out.len() < TERM_REPLY_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        out[0..2].copy_from_slice(&self.protocol_version.to_le_bytes());
        out[2..4].copy_from_slice(&self.reserved.to_le_bytes());
        out[4..8].copy_from_slice(&self.status.to_le_bytes());
        out[8..12].copy_from_slice(&self.line_count.to_le_bytes());
        out[12..16].copy_from_slice(&self.output_len.to_le_bytes());
        Ok(TERM_REPLY_SIZE)
    }

    pub fn decode(input: &[u8]) -> Result<Self, AbiError> {
        if input.len() < TERM_REPLY_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        let reply = Self {
            protocol_version: u16::from_le_bytes([input[0], input[1]]),
            reserved: u16::from_le_bytes([input[2], input[3]]),
            status: u32::from_le_bytes([input[4], input[5], input[6], input[7]]),
            line_count: u32::from_le_bytes([input[8], input[9], input[10], input[11]]),
            output_len: u32::from_le_bytes([input[12], input[13], input[14], input[15]]),
        };
        reply.validate()?;
        Ok(reply)
    }
}

const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(size_of::<TermReply>() == TERM_REPLY_SIZE);
    assert!(offset_of!(TermReply, protocol_version) == 0);
    assert!(offset_of!(TermReply, reserved) == 2);
    assert!(offset_of!(TermReply, status) == 4);
    assert!(offset_of!(TermReply, line_count) == 8);
    assert!(offset_of!(TermReply, output_len) == 12);
};
