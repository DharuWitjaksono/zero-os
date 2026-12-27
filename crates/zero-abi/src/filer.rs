//! Read-only file service ABI contract for Stage 7d app #4.
//!
//! The first implementation uses a bounded in-memory fixture. Storage backends,
//! DMA, and AHCI integration are deliberately outside this contract-only step.

use crate::{check_protocol_version, AbiError, ABI_PROTOCOL_VERSION, HIPC_MAX_INLINE_DATA};

pub const FILER_MAX_PATH_BYTES: usize = 96;
pub const FILER_MAX_NAME_BYTES: usize = 24;
pub const FILER_MAX_LIST_ENTRIES: usize = 4;
pub const FILER_MAX_READ_BYTES: usize = 128;

pub const FILER_PATH_HEADER_SIZE: usize = 4;
pub const FILER_READ_HEADER_SIZE: usize = 16;
pub const FILER_LIST_HEADER_SIZE: usize = 4;
pub const FILER_DIRENT_SIZE: usize = 40;
pub const FILER_STAT_SIZE: usize = 20;
pub const FILER_LIST_REPLY_MAX_SIZE: usize =
    FILER_LIST_HEADER_SIZE + (FILER_MAX_LIST_ENTRIES * FILER_DIRENT_SIZE);
pub const FILER_READ_REPLY_MAX_SIZE: usize = 4 + FILER_MAX_READ_BYTES;

/// Reserved rejection ID only; it is not an implemented file operation.
pub const FILER_WRITE_RESERVED_CMD_ID: u32 = 0x7304;

const FLAG_DIRECTORY: u8 = 1 << 0;
const FLAG_READ_ONLY: u8 = 1 << 1;
const VALID_FLAGS: u8 = FLAG_DIRECTORY | FLAG_READ_ONLY;

const _: () = {
    assert!(FILER_PATH_HEADER_SIZE + FILER_MAX_PATH_BYTES <= HIPC_MAX_INLINE_DATA);
    assert!(FILER_READ_HEADER_SIZE + FILER_MAX_PATH_BYTES <= HIPC_MAX_INLINE_DATA);
    assert!(FILER_LIST_REPLY_MAX_SIZE <= HIPC_MAX_INLINE_DATA);
    assert!(FILER_READ_REPLY_MAX_SIZE <= HIPC_MAX_INLINE_DATA);
};

/// Read-only HIPC commands in the 0x7300 range.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilerCmd {
    List = 0x7301,
    Stat = 0x7302,
    Read = 0x7303,
}

impl FilerCmd {
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0x7301 => Some(Self::List),
            0x7302 => Some(Self::Stat),
            0x7303 => Some(Self::Read),
            _ => None,
        }
    }
}

/// Canonical relative path validation errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilerPathError {
    Empty,
    TooLong,
    NulByte,
    AbsolutePath,
    Traversal,
    InvalidComponent,
}

/// Validate a canonical relative path. "/" is the only root spelling.
pub const fn validate_path_bytes(path: &[u8]) -> Result<(), FilerPathError> {
    if path.is_empty() {
        return Err(FilerPathError::Empty);
    }
    if path.len() > FILER_MAX_PATH_BYTES {
        return Err(FilerPathError::TooLong);
    }
    if path.len() == 1 && path[0] == b'/' {
        return Ok(());
    }
    if path[0] == b'/' {
        return Err(FilerPathError::AbsolutePath);
    }

    let mut component_start = 0usize;
    let mut i = 0usize;
    while i <= path.len() {
        if i == path.len() || path[i] == b'/' {
            let component_len = i - component_start;
            if component_len == 0 {
                return Err(FilerPathError::InvalidComponent);
            }
            if component_len == 1 && path[component_start] == b'.' {
                return Err(FilerPathError::InvalidComponent);
            }
            if component_len == 2
                && path[component_start] == b'.'
                && path[component_start + 1] == b'.'
            {
                return Err(FilerPathError::Traversal);
            }
            component_start = i + 1;
        } else {
            let byte = path[i];
            if byte == 0 {
                return Err(FilerPathError::NulByte);
            }
            if byte < 0x21 || byte > 0x7E || byte == b'\\' || byte == b':' {
                return Err(FilerPathError::InvalidComponent);
            }
        }
        i += 1;
    }
    Ok(())
}

/// Four-byte list reply header. Entry records immediately follow this header.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilerListHeader {
    pub protocol_version: u16,
    pub entry_count: u16,
}

impl FilerListHeader {
    pub const fn new(entry_count: u16) -> Self {
        Self {
            protocol_version: ABI_PROTOCOL_VERSION,
            entry_count,
        }
    }

    pub const fn validate(&self) -> Result<(), AbiError> {
        if let Err(error) = check_protocol_version(self.protocol_version) {
            return Err(error);
        }
        if self.entry_count as usize > FILER_MAX_LIST_ENTRIES {
            return Err(AbiError::DataTooLarge);
        }
        Ok(())
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<usize, AbiError> {
        self.validate()?;
        if out.len() < FILER_LIST_HEADER_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        out[0..2].copy_from_slice(&self.protocol_version.to_le_bytes());
        out[2..4].copy_from_slice(&self.entry_count.to_le_bytes());
        Ok(FILER_LIST_HEADER_SIZE)
    }

    pub fn decode(input: &[u8]) -> Result<Self, AbiError> {
        if input.len() != FILER_LIST_HEADER_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        let header = Self {
            protocol_version: u16::from_le_bytes([input[0], input[1]]),
            entry_count: u16::from_le_bytes([input[2], input[3]]),
        };
        header.validate()?;
        Ok(header)
    }
}

/// Forty-byte directory entry. Byte arrays keep the wire layout padding-free.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilerDirEntry {
    pub name_len: u8,
    pub flags: u8,
    pub name: [u8; FILER_MAX_NAME_BYTES],
    pub size_le: [u8; 8],
    pub reserved: [u8; 6],
}

impl FilerDirEntry {
    pub const fn empty() -> Self {
        Self {
            name_len: 0,
            flags: 0,
            name: [0; FILER_MAX_NAME_BYTES],
            size_le: [0; 8],
            reserved: [0; 6],
        }
    }

    pub fn new(name: &[u8], size: u64, is_dir: bool) -> Result<Self, AbiError> {
        if name.is_empty() || name.len() > FILER_MAX_NAME_BYTES {
            return Err(AbiError::DataTooLarge);
        }
        if name.iter().any(|byte| {
            *byte < 0x21 || *byte > 0x7E || *byte == b'/' || *byte == b'\\' || *byte == b':'
        }) {
            return Err(AbiError::InvalidValue);
        }
        if (name.len() == 1 && name[0] == b'.')
            || (name.len() == 2 && name[0] == b'.' && name[1] == b'.')
        {
            return Err(AbiError::InvalidValue);
        }

        let mut entry = Self::empty();
        entry.name_len = name.len() as u8;
        entry.flags = FLAG_READ_ONLY | if is_dir { FLAG_DIRECTORY } else { 0 };
        entry.name[..name.len()].copy_from_slice(name);
        entry.size_le = size.to_le_bytes();
        Ok(entry)
    }

    pub fn validate(&self) -> Result<(), AbiError> {
        let name_len = self.name_len as usize;
        if name_len == 0 || name_len > FILER_MAX_NAME_BYTES {
            return Err(AbiError::InvalidValue);
        }
        if self.flags & !VALID_FLAGS != 0 || self.flags & FLAG_READ_ONLY == 0 {
            return Err(AbiError::InvalidValue);
        }
        if self.name[..name_len].iter().any(|byte| {
            *byte < 0x21 || *byte > 0x7E || *byte == b'/' || *byte == b'\\' || *byte == b':'
        }) {
            return Err(AbiError::InvalidValue);
        }
        if (name_len == 1 && self.name[0] == b'.')
            || (name_len == 2 && self.name[0] == b'.' && self.name[1] == b'.')
        {
            return Err(AbiError::InvalidValue);
        }
        if self.name[name_len..].iter().any(|byte| *byte != 0)
            || self.reserved.iter().any(|byte| *byte != 0)
        {
            return Err(AbiError::ReservedNonZero);
        }
        Ok(())
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<usize, AbiError> {
        self.validate()?;
        if out.len() < FILER_DIRENT_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        out[0] = self.name_len;
        out[1] = self.flags;
        out[2..26].copy_from_slice(&self.name);
        out[26..34].copy_from_slice(&self.size_le);
        out[34..40].copy_from_slice(&self.reserved);
        Ok(FILER_DIRENT_SIZE)
    }

    pub fn decode(input: &[u8]) -> Result<Self, AbiError> {
        if input.len() != FILER_DIRENT_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        let mut name = [0u8; FILER_MAX_NAME_BYTES];
        name.copy_from_slice(&input[2..26]);
        let mut size_le = [0u8; 8];
        size_le.copy_from_slice(&input[26..34]);
        let mut reserved = [0u8; 6];
        reserved.copy_from_slice(&input[34..40]);
        let entry = Self {
            name_len: input[0],
            flags: input[1],
            name,
            size_le,
            reserved,
        };
        entry.validate()?;
        Ok(entry)
    }

    pub fn name(&self) -> &[u8] {
        let len = (self.name_len as usize).min(self.name.len());
        &self.name[..len]
    }

    pub const fn size(&self) -> u64 {
        u64::from_le_bytes(self.size_le)
    }

    pub const fn is_dir(&self) -> bool {
        self.flags & FLAG_DIRECTORY != 0
    }

    pub const fn readonly(&self) -> bool {
        self.flags & FLAG_READ_ONLY != 0
    }
}

/// Twenty-byte stat reply. The object is always marked read-only.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FilerStatReply {
    pub protocol_version: u16,
    pub reserved0: u16,
    pub size_le: [u8; 8],
    pub flags: u8,
    pub reserved: [u8; 7],
}

impl FilerStatReply {
    pub const fn new(size: u64, is_dir: bool) -> Self {
        Self {
            protocol_version: ABI_PROTOCOL_VERSION,
            reserved0: 0,
            size_le: size.to_le_bytes(),
            flags: FLAG_READ_ONLY | if is_dir { FLAG_DIRECTORY } else { 0 },
            reserved: [0; 7],
        }
    }

    pub const fn validate(&self) -> Result<(), AbiError> {
        if let Err(error) = check_protocol_version(self.protocol_version) {
            return Err(error);
        }
        if self.reserved0 != 0
            || self.reserved[0] != 0
            || self.reserved[1] != 0
            || self.reserved[2] != 0
            || self.reserved[3] != 0
            || self.reserved[4] != 0
            || self.reserved[5] != 0
            || self.reserved[6] != 0
        {
            return Err(AbiError::ReservedNonZero);
        }
        if self.flags & !VALID_FLAGS != 0 || self.flags & FLAG_READ_ONLY == 0 {
            return Err(AbiError::InvalidValue);
        }
        Ok(())
    }

    pub fn encode(&self, out: &mut [u8]) -> Result<usize, AbiError> {
        self.validate()?;
        if out.len() < FILER_STAT_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        out[0..2].copy_from_slice(&self.protocol_version.to_le_bytes());
        out[2..4].copy_from_slice(&self.reserved0.to_le_bytes());
        out[4..12].copy_from_slice(&self.size_le);
        out[12] = self.flags;
        out[13..20].copy_from_slice(&self.reserved);
        Ok(FILER_STAT_SIZE)
    }

    pub fn decode(input: &[u8]) -> Result<Self, AbiError> {
        if input.len() != FILER_STAT_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        let mut size_le = [0u8; 8];
        size_le.copy_from_slice(&input[4..12]);
        let mut reserved = [0u8; 7];
        reserved.copy_from_slice(&input[13..20]);
        let reply = Self {
            protocol_version: u16::from_le_bytes([input[0], input[1]]),
            reserved0: u16::from_le_bytes([input[2], input[3]]),
            size_le,
            flags: input[12],
            reserved,
        };
        reply.validate()?;
        Ok(reply)
    }

    pub const fn size(&self) -> u64 {
        u64::from_le_bytes(self.size_le)
    }

    pub const fn is_dir(&self) -> bool {
        self.flags & FLAG_DIRECTORY != 0
    }

    pub const fn readonly(&self) -> bool {
        self.flags & FLAG_READ_ONLY != 0
    }
}

const _: () = {
    use core::mem::{offset_of, size_of};
    assert!(size_of::<FilerListHeader>() == FILER_LIST_HEADER_SIZE);
    assert!(offset_of!(FilerListHeader, protocol_version) == 0);
    assert!(offset_of!(FilerListHeader, entry_count) == 2);
    assert!(size_of::<FilerDirEntry>() == FILER_DIRENT_SIZE);
    assert!(offset_of!(FilerDirEntry, name_len) == 0);
    assert!(offset_of!(FilerDirEntry, flags) == 1);
    assert!(offset_of!(FilerDirEntry, name) == 2);
    assert!(offset_of!(FilerDirEntry, size_le) == 26);
    assert!(offset_of!(FilerDirEntry, reserved) == 34);
    assert!(size_of::<FilerStatReply>() == FILER_STAT_SIZE);
    assert!(offset_of!(FilerStatReply, protocol_version) == 0);
    assert!(offset_of!(FilerStatReply, reserved0) == 2);
    assert!(offset_of!(FilerStatReply, size_le) == 4);
    assert!(offset_of!(FilerStatReply, flags) == 12);
    assert!(offset_of!(FilerStatReply, reserved) == 13);
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_ids_and_path_validation_fail_closed() {
        assert_eq!(FilerCmd::from_raw(0x7301), Some(FilerCmd::List));
        assert_eq!(FilerCmd::from_raw(0x7302), Some(FilerCmd::Stat));
        assert_eq!(FilerCmd::from_raw(0x7303), Some(FilerCmd::Read));
        assert_eq!(FilerCmd::from_raw(FILER_WRITE_RESERVED_CMD_ID), None);
        assert_eq!(validate_path_bytes(b"/"), Ok(()));
        assert_eq!(validate_path_bytes(b"docs/readme.txt"), Ok(()));
        assert_eq!(validate_path_bytes(b""), Err(FilerPathError::Empty));
        assert_eq!(
            validate_path_bytes(b"../secret"),
            Err(FilerPathError::Traversal)
        );
        assert_eq!(
            validate_path_bytes(b"docs/../secret"),
            Err(FilerPathError::Traversal)
        );
        assert_eq!(validate_path_bytes(b"a\0b"), Err(FilerPathError::NulByte));
        assert_eq!(
            validate_path_bytes(b"/etc/passwd"),
            Err(FilerPathError::AbsolutePath)
        );
        assert_eq!(
            validate_path_bytes(b"a//b"),
            Err(FilerPathError::InvalidComponent)
        );
        assert_eq!(
            validate_path_bytes(b"a/./b"),
            Err(FilerPathError::InvalidComponent)
        );
        assert_eq!(
            validate_path_bytes(&[b'a'; FILER_MAX_PATH_BYTES + 1]),
            Err(FilerPathError::TooLong)
        );
    }

    #[test]
    fn fixed_wire_records_roundtrip_and_reject_corruption() {
        let mut header_bytes = [0u8; FILER_LIST_HEADER_SIZE];
        FilerListHeader::new(2).encode(&mut header_bytes).unwrap();
        assert_eq!(
            FilerListHeader::decode(&header_bytes).unwrap().entry_count,
            2
        );

        let entry = FilerDirEntry::new(b"README.TXT", 17, false).unwrap();
        let mut entry_bytes = [0u8; FILER_DIRENT_SIZE];
        entry.encode(&mut entry_bytes).unwrap();
        let decoded = FilerDirEntry::decode(&entry_bytes).unwrap();
        assert_eq!(decoded.name(), b"README.TXT");
        assert_eq!(decoded.size(), 17);
        assert!(!decoded.is_dir());
        assert!(decoded.readonly());

        entry_bytes[39] = 1;
        assert_eq!(
            FilerDirEntry::decode(&entry_bytes),
            Err(AbiError::ReservedNonZero)
        );

        let stat = FilerStatReply::new(17, false);
        let mut stat_bytes = [0u8; FILER_STAT_SIZE];
        stat.encode(&mut stat_bytes).unwrap();
        let decoded_stat = FilerStatReply::decode(&stat_bytes).unwrap();
        assert_eq!(decoded_stat.size(), 17);
        assert!(decoded_stat.readonly());
    }
}
