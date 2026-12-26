//! Single source-of-truth ABI contract for ZERO OS (Stage 7a).
//!
//! Pure `#[repr(C)]` types, syscall numbers, error codes, and HIPC/SHM headers
//! shared across kernel, system services, and future user-space crates.
//! No `unsafe`, no heap allocation, fail-closed `protocol_version: u16` checks.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

pub mod filer;
pub use filer::{
    validate_path_bytes, FilerCmd, FilerDirEntry, FilerListHeader, FilerPathError,
    FilerStatReply, FILER_DIRENT_SIZE, FILER_LIST_HEADER_SIZE, FILER_LIST_REPLY_MAX_SIZE,
    FILER_MAX_LIST_ENTRIES, FILER_MAX_NAME_BYTES, FILER_MAX_PATH_BYTES, FILER_MAX_READ_BYTES,
    FILER_PATH_HEADER_SIZE, FILER_READ_HEADER_SIZE, FILER_READ_REPLY_MAX_SIZE, FILER_STAT_SIZE,
    FILER_WRITE_RESERVED_CMD_ID,
};
pub mod monitor;
pub use monitor::{MonitorCmd, MonitorSnapshot, MONITOR_SNAPSHOT_SIZE};
pub mod settings;
pub use settings::{Appearance, SettingKey, SettingsCmd, SettingsEntry, SETTINGS_ENTRY_SIZE};
pub mod term;
pub use term::{
    validate_line_bytes, TermCmd, TermReply, TermStatus, TERM_MAX_LINE_BYTES, TERM_REPLY_SIZE,
};

/// Current wire/ABI protocol version. Mismatches MUST fail closed.
pub const ABI_PROTOCOL_VERSION: u16 = 1;

/// Magic identifying an HIPC message header (`"HIPC"` little-endian).
pub const HIPC_MAGIC: u32 = 0x4350_4948;

/// Fixed 256-byte (`0x100`) per-thread TLS IPC buffer size.
pub const TLS_IPC_SIZE: usize = 0x100;

/// Fixed size of `HipcHeader` in bytes.
pub const HIPC_HEADER_SIZE: usize = 16;

/// Maximum capability handles carried inline in a single HIPC message.
pub const HIPC_MAX_HANDLES: usize = 8;

/// Maximum inline payload bytes after header + max handle slots.
pub const HIPC_MAX_INLINE_DATA: usize = TLS_IPC_SIZE - HIPC_HEADER_SIZE - (HIPC_MAX_HANDLES * 4);

/// Magic identifying an SHM/VMO descriptor header (`"SHM0"` little-endian).
pub const SHM_MAGIC: u32 = 0x304D_4853;

/// Fixed 4 KiB base page size for bulk shared memory VMOs.
pub const SHM_PAGE_SIZE: usize = 4096;

/// Standard 512-byte storage sector size.
pub const SECTOR_SIZE_512: usize = 512;

/// Syscall numbers matching `zero-kernel` dispatch (`nr` in `rax`).
#[repr(u64)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyscallNumber {
    /// Echo health probe (`arg0 = 0x5A5A` -> `0xA5A5`).
    Ping = 1,
    /// Record a diagnostic return value from Ring 3.
    Report = 2,
    /// Validate a user-space virtual address range `[arg0, arg0 + arg1)`.
    ValidateUserPtr = 3,
    /// Terminate current Ring 3 execution and return to caller frame.
    Exit = 4,
    /// Read Ring 3 LAPIC timer preemption counter.
    GetRing3IrqCount = 5,
}

impl SyscallNumber {
    /// Fail-closed conversion from raw `rax` syscall number.
    pub const fn from_raw(raw: u64) -> Option<Self> {
        match raw {
            1 => Some(Self::Ping),
            2 => Some(Self::Report),
            3 => Some(Self::ValidateUserPtr),
            4 => Some(Self::Exit),
            5 => Some(Self::GetRing3IrqCount),
            _ => None,
        }
    }
}

/// Canonical ABI error codes (negative values on wire or explicit `AbiError`).
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbiError {
    InvalidMagic = -1,
    VersionMismatch = -2,
    InvalidSyscall = -3,
    BadPointer = -4,
    DataTooLarge = -5,
    TooManyHandles = -6,
    InvalidAlignment = -7,
    ZeroLength = -8,
    ReservedNonZero = -9,
    BufferTooSmall = -10,
    InvalidObjectId = -11,
    InvalidRightsMask = -12,
    InvalidValue = -13,
}

/// Validate that a peer/header `protocol_version` matches `ABI_PROTOCOL_VERSION`.
/// Always fails closed on any mismatch (older or newer).
pub const fn check_protocol_version(version: u16) -> Result<(), AbiError> {
    if version == ABI_PROTOCOL_VERSION {
        Ok(())
    } else {
        Err(AbiError::VersionMismatch)
    }
}

/// Bitmask capability rights inspired by Horizon OS / Zircon Object-Handle-Rights.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights(u32);

impl Rights {
    pub const NONE: Self = Self(0);
    pub const READ: Self = Self(1 << 0);
    pub const WRITE: Self = Self(1 << 1);
    pub const DUPLICATE: Self = Self(1 << 2);
    pub const TRANSFER: Self = Self(1 << 3);
    pub const SIGNAL: Self = Self(1 << 4);
    pub const WAIT: Self = Self(1 << 5);
    pub const ALL: Self = Self(
        Self::READ.0
            | Self::WRITE.0
            | Self::DUPLICATE.0
            | Self::TRANSFER.0
            | Self::SIGNAL.0
            | Self::WAIT.0,
    );

    pub const fn from_bits(bits: u32) -> Result<Self, AbiError> {
        if (bits & !Self::ALL.0) != 0 {
            return Err(AbiError::InvalidRightsMask);
        }
        Ok(Self(bits))
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }

    pub const fn is_subset_of(self, superset: Self) -> bool {
        (self.0 & !superset.0) == 0
    }

    pub const fn is_valid(self) -> bool {
        (self.0 & !Self::ALL.0) == 0
    }
}

/// Versioned 16-byte HIPC message header (`#[repr(C)]`, zero padding).
///
/// Layout:
/// - `[0..4]`   `magic` (`HIPC_MAGIC`)
/// - `[4..8]`   `cmd_id`
/// - `[8..10]`  `protocol_version` (`ABI_PROTOCOL_VERSION`)
/// - `[10..12]` `data_len` (`<= HIPC_MAX_INLINE_DATA`)
/// - `[12]`     `handle_count` (`<= HIPC_MAX_HANDLES`)
/// - `[13]`     `flags`
/// - `[14..16]` `reserved` (must be `0`)
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HipcHeader {
    pub magic: u32,
    pub cmd_id: u32,
    pub protocol_version: u16,
    pub data_len: u16,
    pub handle_count: u8,
    pub flags: u8,
    pub reserved: u16,
}

impl HipcHeader {
    pub const fn new(cmd_id: u32, data_len: u16, handle_count: u8, flags: u8) -> Self {
        Self {
            magic: HIPC_MAGIC,
            cmd_id,
            protocol_version: ABI_PROTOCOL_VERSION,
            data_len,
            handle_count,
            flags,
            reserved: 0,
        }
    }

    /// Strict fail-closed validation of magic, version, bounds, and reserved bytes.
    pub const fn validate(&self) -> Result<(), AbiError> {
        if self.magic != HIPC_MAGIC {
            return Err(AbiError::InvalidMagic);
        }
        if self.protocol_version != ABI_PROTOCOL_VERSION {
            return Err(AbiError::VersionMismatch);
        }
        if self.reserved != 0 {
            return Err(AbiError::ReservedNonZero);
        }
        if self.handle_count as usize > HIPC_MAX_HANDLES {
            return Err(AbiError::TooManyHandles);
        }
        if self.data_len as usize > HIPC_MAX_INLINE_DATA {
            return Err(AbiError::DataTooLarge);
        }
        Ok(())
    }

    /// Total encoded wire length in bytes (header + handles + inline payload).
    pub const fn encoded_len(&self) -> Result<usize, AbiError> {
        match self.validate() {
            Ok(()) => {
                let total =
                    HIPC_HEADER_SIZE + (self.handle_count as usize) * 4 + (self.data_len as usize);
                if total <= TLS_IPC_SIZE {
                    Ok(total)
                } else {
                    Err(AbiError::BufferTooSmall)
                }
            }
            Err(e) => Err(e),
        }
    }
}

/// Versioned 24-byte SHM/VMO descriptor header (`#[repr(C)]`, zero padding).
///
/// Layout:
/// - `[0..4]`   `magic` (`SHM_MAGIC`)
/// - `[4..6]`   `protocol_version` (`ABI_PROTOCOL_VERSION`)
/// - `[6..8]`   `flags`
/// - `[8..16]`  `object_id` (non-zero kernel object id)
/// - `[16..24]` `byte_len` (non-zero, page-aligned to `SHM_PAGE_SIZE`)
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShmHeader {
    pub magic: u32,
    pub protocol_version: u16,
    pub flags: u16,
    pub object_id: u64,
    pub byte_len: u64,
}

impl ShmHeader {
    pub const fn new(object_id: u64, byte_len: u64, flags: u16) -> Self {
        Self {
            magic: SHM_MAGIC,
            protocol_version: ABI_PROTOCOL_VERSION,
            flags,
            object_id,
            byte_len,
        }
    }

    /// Strict fail-closed validation of magic, version, object id, length, and 4 KiB alignment.
    pub const fn validate(&self) -> Result<(), AbiError> {
        if self.magic != SHM_MAGIC {
            return Err(AbiError::InvalidMagic);
        }
        if self.protocol_version != ABI_PROTOCOL_VERSION {
            return Err(AbiError::VersionMismatch);
        }
        if self.object_id == 0 {
            return Err(AbiError::InvalidObjectId);
        }
        if self.byte_len == 0 {
            return Err(AbiError::ZeroLength);
        }
        if !(self.byte_len as usize).is_multiple_of(SHM_PAGE_SIZE) {
            return Err(AbiError::InvalidAlignment);
        }
        Ok(())
    }
}

// Compile-time wire layout assertions: zero implicit padding guaranteed.
const _: () = {
    assert!(core::mem::size_of::<HipcHeader>() == HIPC_HEADER_SIZE);
    assert!(core::mem::offset_of!(HipcHeader, magic) == 0);
    assert!(core::mem::offset_of!(HipcHeader, cmd_id) == 4);
    assert!(core::mem::offset_of!(HipcHeader, protocol_version) == 8);
    assert!(core::mem::offset_of!(HipcHeader, data_len) == 10);
    assert!(core::mem::offset_of!(HipcHeader, handle_count) == 12);
    assert!(core::mem::offset_of!(HipcHeader, flags) == 13);
    assert!(core::mem::offset_of!(HipcHeader, reserved) == 14);

    assert!(core::mem::size_of::<Rights>() == core::mem::size_of::<u32>());
    assert!(core::mem::align_of::<Rights>() == core::mem::align_of::<u32>());

    assert!(core::mem::size_of::<ShmHeader>() == 24);
    assert!(core::mem::offset_of!(ShmHeader, magic) == 0);
    assert!(core::mem::offset_of!(ShmHeader, protocol_version) == 4);
    assert!(core::mem::offset_of!(ShmHeader, flags) == 6);
    assert!(core::mem::offset_of!(ShmHeader, object_id) == 8);
    assert!(core::mem::offset_of!(ShmHeader, byte_len) == 16);
};

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    #[test]
    fn header_sizes_match_wire_contract() {
        assert_eq!(size_of::<HipcHeader>(), HIPC_HEADER_SIZE);
        assert_eq!(size_of::<ShmHeader>(), 24);
        assert_eq!(HIPC_MAX_INLINE_DATA, 208);
    }

    #[test]
    fn protocol_version_fails_closed_on_mismatch() {
        assert_eq!(check_protocol_version(ABI_PROTOCOL_VERSION), Ok(()));
        assert_eq!(check_protocol_version(0), Err(AbiError::VersionMismatch));
        assert_eq!(
            check_protocol_version(ABI_PROTOCOL_VERSION + 1),
            Err(AbiError::VersionMismatch)
        );
    }

    #[test]
    fn syscall_numbers_match_kernel_and_reject_unknown() {
        assert_eq!(SyscallNumber::from_raw(1), Some(SyscallNumber::Ping));
        assert_eq!(SyscallNumber::from_raw(2), Some(SyscallNumber::Report));
        assert_eq!(
            SyscallNumber::from_raw(3),
            Some(SyscallNumber::ValidateUserPtr)
        );
        assert_eq!(SyscallNumber::from_raw(4), Some(SyscallNumber::Exit));
        assert_eq!(
            SyscallNumber::from_raw(5),
            Some(SyscallNumber::GetRing3IrqCount)
        );
        assert_eq!(SyscallNumber::from_raw(0), None);
        assert_eq!(SyscallNumber::from_raw(6), None);
        assert_eq!(SyscallNumber::from_raw(u64::MAX), None);
    }

    #[test]
    fn hipc_header_valid_and_negative_cases() {
        let ok = HipcHeader::new(42, 64, 2, 0);
        assert_eq!(ok.validate(), Ok(()));
        assert_eq!(ok.encoded_len(), Ok(16 + 8 + 64));

        let max = HipcHeader::new(1, HIPC_MAX_INLINE_DATA as u16, HIPC_MAX_HANDLES as u8, 0);
        assert_eq!(max.encoded_len(), Ok(TLS_IPC_SIZE));

        let mut bad_magic = ok;
        bad_magic.magic = 0xDEAD_BEEF;
        assert_eq!(bad_magic.validate(), Err(AbiError::InvalidMagic));

        let mut bad_ver = ok;
        bad_ver.protocol_version = ABI_PROTOCOL_VERSION + 1;
        assert_eq!(bad_ver.validate(), Err(AbiError::VersionMismatch));

        let mut bad_rsv = ok;
        bad_rsv.reserved = 1;
        assert_eq!(bad_rsv.validate(), Err(AbiError::ReservedNonZero));

        let bad_handles = HipcHeader::new(1, 0, (HIPC_MAX_HANDLES + 1) as u8, 0);
        assert_eq!(bad_handles.validate(), Err(AbiError::TooManyHandles));

        let bad_data = HipcHeader::new(1, (HIPC_MAX_INLINE_DATA + 1) as u16, 0, 0);
        assert_eq!(bad_data.validate(), Err(AbiError::DataTooLarge));
    }

    #[test]
    fn shm_header_valid_and_negative_cases() {
        let ok = ShmHeader::new(7, SHM_PAGE_SIZE as u64, 0);
        assert_eq!(ok.validate(), Ok(()));

        let mut bad_magic = ok;
        bad_magic.magic = 0;
        assert_eq!(bad_magic.validate(), Err(AbiError::InvalidMagic));

        let mut bad_ver = ok;
        bad_ver.protocol_version = 99;
        assert_eq!(bad_ver.validate(), Err(AbiError::VersionMismatch));

        let zero_obj = ShmHeader::new(0, SHM_PAGE_SIZE as u64, 0);
        assert_eq!(zero_obj.validate(), Err(AbiError::InvalidObjectId));

        let zero_len = ShmHeader::new(7, 0, 0);
        assert_eq!(zero_len.validate(), Err(AbiError::ZeroLength));

        let unaligned = ShmHeader::new(7, 512, 0);
        assert_eq!(unaligned.validate(), Err(AbiError::InvalidAlignment));
    }

    #[test]
    fn rights_bitmask_layout_and_negative_cases() {
        assert_eq!(size_of::<Rights>(), size_of::<u32>());
        assert_eq!(Rights::NONE.bits(), 0);
        assert_eq!(Rights::READ.bits(), 1 << 0);
        assert_eq!(Rights::WRITE.bits(), 1 << 1);
        assert_eq!(Rights::DUPLICATE.bits(), 1 << 2);
        assert_eq!(Rights::TRANSFER.bits(), 1 << 3);
        assert_eq!(Rights::SIGNAL.bits(), 1 << 4);
        assert_eq!(Rights::WAIT.bits(), 1 << 5);
        assert_eq!(Rights::ALL.bits(), 63);

        for bit in 0..6 {
            let r = Rights::from_bits(1 << bit).unwrap();
            assert!(r.is_valid());
            assert!(Rights::ALL.contains(r));
            assert!(r.is_subset_of(Rights::ALL));
        }

        assert_eq!(Rights::from_bits(Rights::ALL.bits()), Ok(Rights::ALL));
        assert_eq!(Rights::from_bits(1 << 6), Err(AbiError::InvalidRightsMask));
        assert_eq!(Rights::from_bits(1 << 31), Err(AbiError::InvalidRightsMask));
        assert_eq!(
            Rights::from_bits(u32::MAX),
            Err(AbiError::InvalidRightsMask)
        );
    }
}
