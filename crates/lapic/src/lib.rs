#![no_std]

//! Minimal clean-room x86-64 xAPIC (Local APIC) MMIO helper library.
//! All register accesses use `read_volatile` / `write_volatile` with zero
//! `&T` / `&mut T` references to MMIO memory.

use core::ptr::{read_volatile, write_volatile};

pub const DEFAULT_LAPIC_BASE: u64 = 0xFEE0_0000;

pub const REG_ID: usize = 0x020;
pub const REG_VERSION: usize = 0x030;
pub const REG_TPR: usize = 0x080;
pub const REG_EOI: usize = 0x0B0;
pub const REG_SVR: usize = 0x0F0;
pub const REG_ICR_LOW: usize = 0x300;
pub const REG_ICR_HIGH: usize = 0x310;
pub const REG_LVT_TIMER: usize = 0x320;
pub const REG_TIMER_INIT: usize = 0x380;
pub const REG_TIMER_CUR: usize = 0x390;
pub const REG_TIMER_DIV: usize = 0x3E0;

pub const SVR_ENABLE: u32 = 1 << 8;
pub const LVT_MASKED: u32 = 1 << 16;
pub const LVT_TIMER_PERIODIC: u32 = 1 << 17;
pub const TIMER_DIV_16: u32 = 0x3;
pub const ICR_DELIVERY_FIXED: u32 = 0b000 << 8;
pub const ICR_DELIVERY_INIT: u32 = 0b101 << 8;
pub const ICR_DELIVERY_STARTUP: u32 = 0b110 << 8;
pub const ICR_LEVEL_ASSERT: u32 = 1 << 14;
pub const ICR_TRIGGER_LEVEL: u32 = 1 << 15;
pub const ICR_DELIVERY_PENDING: u32 = 1 << 12;
pub const ICR_SHORTHAND_ALL_EXCL_SELF: u32 = 0b11 << 18;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LapicError {
    NullOrUnalignedBase,
    InvalidTrampolinePage,
    IcrTimeout,
}

#[inline]
pub fn validate_base(base: u64) -> Result<(), LapicError> {
    if base == 0 || (base & 0xFFF) != 0 {
        return Err(LapicError::NullOrUnalignedBase);
    }
    Ok(())
}

/// Encode ICR high word for a physical destination APIC ID (xAPIC mode).
#[inline]
pub const fn icr_high_dest(apic_id: u8) -> u32 {
    (apic_id as u32) << 24
}

/// Encode ICR low word for a fixed-vector edge-triggered IPI (optional all-excluding-self).
#[inline]
pub const fn icr_low_fixed(vector: u8, all_excluding_self: bool) -> u32 {
    let shorthand = if all_excluding_self {
        ICR_SHORTHAND_ALL_EXCL_SELF
    } else {
        0
    };
    ICR_DELIVERY_FIXED | ICR_LEVEL_ASSERT | shorthand | (vector as u32)
}

/// Encode ICR low word for INIT IPI assert or deassert.
#[inline]
pub const fn icr_low_init(assert: bool) -> u32 {
    if assert {
        ICR_DELIVERY_INIT | ICR_LEVEL_ASSERT | ICR_TRIGGER_LEVEL
    } else {
        ICR_DELIVERY_INIT | ICR_TRIGGER_LEVEL
    }
}

/// Encode ICR low word for SIPI targeting a 4 KiB-aligned page below 1 MiB.
pub const fn icr_low_sipi(trampoline_phys: u64) -> Result<u32, LapicError> {
    if (trampoline_phys & 0xFFF) != 0 || trampoline_phys >= 0x10_0000 {
        return Err(LapicError::InvalidTrampolinePage);
    }
    let vector = (trampoline_phys >> 12) as u32;
    Ok(ICR_DELIVERY_STARTUP | vector)
}

/// Read a 32-bit xAPIC register using volatile MMIO access.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page (uncached).
pub unsafe fn read_reg(base: u64, offset: usize) -> u32 {
    debug_assert!(validate_base(base).is_ok());
    debug_assert!((offset & 0xF) == 0 && offset <= 0x3F0);
    let ptr = (base as usize + offset) as *const u32;
    read_volatile(ptr)
}

/// Write a 32-bit xAPIC register using volatile MMIO access.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page (uncached).
pub unsafe fn write_reg(base: u64, offset: usize, value: u32) {
    debug_assert!(validate_base(base).is_ok());
    debug_assert!((offset & 0xF) == 0 && offset <= 0x3F0);
    let ptr = (base as usize + offset) as *mut u32;
    write_volatile(ptr, value);
}

/// Read the current CPU's Local APIC ID (bits 24..31 of `REG_ID`).
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn current_apic_id(base: u64) -> Result<u8, LapicError> {
    validate_base(base)?;
    Ok((read_reg(base, REG_ID) >> 24) as u8)
}

/// Read Local APIC version register (low 8 bits).
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn version(base: u64) -> Result<u8, LapicError> {
    validate_base(base)?;
    Ok((read_reg(base, REG_VERSION) & 0xFF) as u8)
}

/// Enable the Local APIC via SVR with the given spurious interrupt vector.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn enable(base: u64, spurious_vector: u8) -> Result<(), LapicError> {
    validate_base(base)?;
    write_reg(base, REG_TPR, 0);
    let svr = read_reg(base, REG_SVR);
    write_reg(
        base,
        REG_SVR,
        (svr & !0xFF) | SVR_ENABLE | (spurious_vector as u32),
    );
    Ok(())
}

/// Signal End-Of-Interrupt (EOI) to the Local APIC.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn eoi(base: u64) -> Result<(), LapicError> {
    validate_base(base)?;
    write_reg(base, REG_EOI, 0);
    Ok(())
}

/// Start the Local APIC timer in periodic mode with divider 16 on `vector`.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn start_periodic_timer(
    base: u64,
    vector: u8,
    init_count: u32,
) -> Result<(), LapicError> {
    validate_base(base)?;
    write_reg(base, REG_TIMER_DIV, TIMER_DIV_16);
    write_reg(base, REG_LVT_TIMER, LVT_TIMER_PERIODIC | (vector as u32));
    write_reg(base, REG_TIMER_INIT, init_count);
    Ok(())
}

/// Stop and mask the Local APIC timer.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn stop_timer(base: u64) -> Result<(), LapicError> {
    validate_base(base)?;
    write_reg(base, REG_TIMER_INIT, 0);
    write_reg(base, REG_LVT_TIMER, LVT_MASKED);
    Ok(())
}

/// Wait until the ICR delivery status bit clears.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn wait_icr_idle(base: u64, max_spins: u32) -> Result<(), LapicError> {
    validate_base(base)?;
    for _ in 0..max_spins {
        if (read_reg(base, REG_ICR_LOW) & ICR_DELIVERY_PENDING) == 0 {
            return Ok(());
        }
        core::hint::spin_loop();
    }
    Err(LapicError::IcrTimeout)
}

/// Send a fixed-vector IPI (e.g. TLB shootdown) to `apic_id`.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn send_fixed_ipi(base: u64, apic_id: u8, vector: u8) -> Result<(), LapicError> {
    validate_base(base)?;
    wait_icr_idle(base, 100_000)?;
    write_reg(base, REG_ICR_HIGH, icr_high_dest(apic_id));
    write_reg(base, REG_ICR_LOW, icr_low_fixed(vector, false));
    wait_icr_idle(base, 100_000)
}

/// Broadcast a fixed-vector IPI (e.g. TLB shootdown) to all online CPUs excluding self.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn send_fixed_ipi_all_excluding_self(base: u64, vector: u8) -> Result<(), LapicError> {
    validate_base(base)?;
    wait_icr_idle(base, 100_000)?;
    write_reg(base, REG_ICR_HIGH, 0);
    write_reg(base, REG_ICR_LOW, icr_low_fixed(vector, true));
    wait_icr_idle(base, 100_000)
}

/// Send an INIT IPI (assert or deassert) to `apic_id`.
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page.
pub unsafe fn send_init_ipi(base: u64, apic_id: u8, assert: bool) -> Result<(), LapicError> {
    validate_base(base)?;
    wait_icr_idle(base, 100_000)?;
    write_reg(base, REG_ICR_HIGH, icr_high_dest(apic_id));
    write_reg(base, REG_ICR_LOW, icr_low_init(assert));
    wait_icr_idle(base, 100_000)
}

/// Send a SIPI to `apic_id` targeting `trampoline_phys` (4 KiB-aligned, < 1 MiB).
///
/// # Safety
/// `base` must point to a mapped, page-aligned xAPIC MMIO page and
/// `trampoline_phys` must already hold valid 16-bit real-mode startup code.
pub unsafe fn send_sipi(base: u64, apic_id: u8, trampoline_phys: u64) -> Result<(), LapicError> {
    validate_base(base)?;
    let low = icr_low_sipi(trampoline_phys)?;
    wait_icr_idle(base, 100_000)?;
    write_reg(base, REG_ICR_HIGH, icr_high_dest(apic_id));
    write_reg(base, REG_ICR_LOW, low);
    wait_icr_idle(base, 100_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_validation_rejects_null_and_unaligned() {
        assert_eq!(validate_base(0), Err(LapicError::NullOrUnalignedBase));
        assert_eq!(
            validate_base(DEFAULT_LAPIC_BASE + 4),
            Err(LapicError::NullOrUnalignedBase)
        );
        assert_eq!(validate_base(DEFAULT_LAPIC_BASE), Ok(()));
    }

    #[test]
    fn icr_encoding_matches_xapic_spec() {
        assert_eq!(icr_high_dest(3), 0x0300_0000);
        assert_eq!(icr_low_init(true), 0x0000_C500);
        assert_eq!(icr_low_init(false), 0x0000_8500);
        assert_eq!(icr_low_sipi(0x8000), Ok(0x0000_0608));
        assert_eq!(icr_low_fixed(0xFE, false), 0x0000_40FE);
        assert_eq!(icr_low_fixed(0xFE, true), 0x000C_40FE);
    }

    #[test]
    fn sipi_rejects_unaligned_and_above_1mb() {
        assert_eq!(icr_low_sipi(0x8100), Err(LapicError::InvalidTrampolinePage));
        assert_eq!(
            icr_low_sipi(0x10_0000),
            Err(LapicError::InvalidTrampolinePage)
        );
    }
}
