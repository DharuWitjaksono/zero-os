//! Read-only telemetry protocol contract for `zero-monitor` (Stage 7d).
//!
//! Single source-of-truth command IDs and `#[repr(C)]` snapshot wire format
//! shared across kernel telemetry providers and the `zero-monitor` app.
//! Zero `unsafe`, no heap allocation, fail-closed validation.

use crate::{AbiError, ABI_PROTOCOL_VERSION, HIPC_MAX_INLINE_DATA};

/// Fixed wire size of `MonitorSnapshot` in bytes.
pub const MONITOR_SNAPSHOT_SIZE: usize = 48;

/// Read-only `zero-monitor` HIPC command IDs (`0x7000` range).
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorCmd {
    /// Request a full validated 48-byte `MonitorSnapshot`.
    GetSnapshot = 0x7001,
    /// Request only the registered `sm` service count (`u32` little-endian).
    GetServiceCount = 0x7002,
}

impl MonitorCmd {
    /// Fail-closed conversion from raw HIPC `cmd_id`.
    pub const fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            0x7001 => Some(Self::GetSnapshot),
            0x7002 => Some(Self::GetServiceCount),
            _ => None,
        }
    }
}

/// Versioned 48-byte read-only system telemetry snapshot (`#[repr(C)]`, zero padding).
///
/// Layout:
/// - `[0..2]`   `protocol_version` (`ABI_PROTOCOL_VERSION`)
/// - `[2..4]`   `reserved` (must be `0`)
/// - `[4..8]`   `cpus_online` (must be `> 0`)
/// - `[8..12]`  `cpus_madt` (must be `>= cpus_online`)
/// - `[12..16]` `service_count`
/// - `[16..24]` `pmm_usable_pages`
/// - `[24..32]` `pmm_free_pages` (must be `<= pmm_usable_pages`)
/// - `[32..40]` `uptime_ticks`
/// - `[40..48]` `irq_count`
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorSnapshot {
    pub protocol_version: u16,
    pub reserved: u16,
    pub cpus_online: u32,
    pub cpus_madt: u32,
    pub service_count: u32,
    pub pmm_usable_pages: u64,
    pub pmm_free_pages: u64,
    pub uptime_ticks: u64,
    pub irq_count: u64,
}

impl MonitorSnapshot {
    pub const fn new(
        cpus_online: u32,
        cpus_madt: u32,
        service_count: u32,
        pmm_usable_pages: u64,
        pmm_free_pages: u64,
        uptime_ticks: u64,
        irq_count: u64,
    ) -> Self {
        Self {
            protocol_version: ABI_PROTOCOL_VERSION,
            reserved: 0,
            cpus_online,
            cpus_madt,
            service_count,
            pmm_usable_pages,
            pmm_free_pages,
            uptime_ticks,
            irq_count,
        }
    }

    /// Strict fail-closed validation of version, reserved bytes, CPU bounds, and PMM bounds.
    pub const fn validate(&self) -> Result<(), AbiError> {
        if self.protocol_version != ABI_PROTOCOL_VERSION {
            return Err(AbiError::VersionMismatch);
        }
        if self.reserved != 0 {
            return Err(AbiError::ReservedNonZero);
        }
        if self.cpus_online == 0 || self.cpus_madt < self.cpus_online {
            return Err(AbiError::InvalidValue);
        }
        if self.pmm_free_pages > self.pmm_usable_pages {
            return Err(AbiError::InvalidValue);
        }
        Ok(())
    }

    /// Encode this validated snapshot into `dst` as little-endian bytes.
    pub fn encode_to(&self, dst: &mut [u8]) -> Result<usize, AbiError> {
        self.validate()?;
        if dst.len() < MONITOR_SNAPSHOT_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        dst[0..2].copy_from_slice(&self.protocol_version.to_le_bytes());
        dst[2..4].copy_from_slice(&self.reserved.to_le_bytes());
        dst[4..8].copy_from_slice(&self.cpus_online.to_le_bytes());
        dst[8..12].copy_from_slice(&self.cpus_madt.to_le_bytes());
        dst[12..16].copy_from_slice(&self.service_count.to_le_bytes());
        dst[16..24].copy_from_slice(&self.pmm_usable_pages.to_le_bytes());
        dst[24..32].copy_from_slice(&self.pmm_free_pages.to_le_bytes());
        dst[32..40].copy_from_slice(&self.uptime_ticks.to_le_bytes());
        dst[40..48].copy_from_slice(&self.irq_count.to_le_bytes());
        Ok(MONITOR_SNAPSHOT_SIZE)
    }

    /// Decode and validate a snapshot from little-endian bytes.
    pub fn decode_from(src: &[u8]) -> Result<Self, AbiError> {
        if src.len() < MONITOR_SNAPSHOT_SIZE {
            return Err(AbiError::BufferTooSmall);
        }
        let snap = Self {
            protocol_version: u16::from_le_bytes([src[0], src[1]]),
            reserved: u16::from_le_bytes([src[2], src[3]]),
            cpus_online: u32::from_le_bytes([src[4], src[5], src[6], src[7]]),
            cpus_madt: u32::from_le_bytes([src[8], src[9], src[10], src[11]]),
            service_count: u32::from_le_bytes([src[12], src[13], src[14], src[15]]),
            pmm_usable_pages: u64::from_le_bytes([
                src[16], src[17], src[18], src[19], src[20], src[21], src[22], src[23],
            ]),
            pmm_free_pages: u64::from_le_bytes([
                src[24], src[25], src[26], src[27], src[28], src[29], src[30], src[31],
            ]),
            uptime_ticks: u64::from_le_bytes([
                src[32], src[33], src[34], src[35], src[36], src[37], src[38], src[39],
            ]),
            irq_count: u64::from_le_bytes([
                src[40], src[41], src[42], src[43], src[44], src[45], src[46], src[47],
            ]),
        };
        snap.validate()?;
        Ok(snap)
    }

    /// Number of currently allocated PMM pages (`usable - free`, saturating).
    pub const fn pmm_used_pages(&self) -> u64 {
        self.pmm_usable_pages.saturating_sub(self.pmm_free_pages)
    }

    /// Integer RAM usage percentage (`0..=100`), overflow-safe and float-free.
    pub const fn pmm_used_percent(&self) -> u8 {
        if self.pmm_usable_pages == 0 {
            return 0;
        }
        let used = self.pmm_used_pages() as u128;
        let usable = self.pmm_usable_pages as u128;
        ((used * 100) / usable) as u8
    }
}

// Compile-time wire layout assertions: zero implicit padding and fits inside HIPC inline zone.
const _: () = {
    assert!(core::mem::size_of::<MonitorSnapshot>() == MONITOR_SNAPSHOT_SIZE);
    assert!(MONITOR_SNAPSHOT_SIZE <= HIPC_MAX_INLINE_DATA);
    assert!(core::mem::offset_of!(MonitorSnapshot, protocol_version) == 0);
    assert!(core::mem::offset_of!(MonitorSnapshot, reserved) == 2);
    assert!(core::mem::offset_of!(MonitorSnapshot, cpus_online) == 4);
    assert!(core::mem::offset_of!(MonitorSnapshot, cpus_madt) == 8);
    assert!(core::mem::offset_of!(MonitorSnapshot, service_count) == 12);
    assert!(core::mem::offset_of!(MonitorSnapshot, pmm_usable_pages) == 16);
    assert!(core::mem::offset_of!(MonitorSnapshot, pmm_free_pages) == 24);
    assert!(core::mem::offset_of!(MonitorSnapshot, uptime_ticks) == 32);
    assert!(core::mem::offset_of!(MonitorSnapshot, irq_count) == 40);
};
