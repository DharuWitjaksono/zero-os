#![no_std]
#![forbid(unsafe_code)]

use core::mem::size_of;
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};

pub const KERNEL_CODE_SELECTOR: u16 = 0x08;
pub const KERNEL_DATA_SELECTOR: u16 = 0x10;
pub const TSS_SELECTOR: u16 = 0x18;
pub const USER_DATA_SELECTOR: u16 = 0x2B;
pub const USER_CODE_SELECTOR: u16 = 0x33;

pub const PIC1_OFFSET: u8 = 0x20;
pub const PIC2_OFFSET: u8 = 0x28;
pub const TIMER_VECTOR: u8 = PIC1_OFFSET;
pub const PIT_BASE_HZ: u32 = 1_193_182;

pub const DOUBLE_FAULT_VECTOR: u8 = 8;
pub const DOUBLE_FAULT_IST_INDEX: u8 = 1;
pub const PAGE_FAULT_VECTOR: u8 = 14;

pub const GDT_ENTRY_COUNT: usize = 7;
pub const IDT_ENTRY_COUNT: usize = 256;

const GDT_KERNEL_CODE_64: u64 = 0x00AF_9A00_0000_FFFF;
const GDT_KERNEL_DATA_64: u64 = 0x00CF_9200_0000_FFFF;
const GDT_USER_DATA_64: u64 = 0x00CF_F200_0000_FFFF;
const GDT_USER_CODE_64: u64 = 0x00AF_FA00_0000_FFFF;
const IDT_INTERRUPT_GATE_ATTR: u8 = 0x8E;

/// Encode `IA32_STAR` for 64-bit `SYSCALL`/`SYSRET`:
/// - `SYSCALL`: `CS = 0x08`, `SS = 0x10`
/// - `SYSRET`: `SS = 0x23 + 8 = 0x2B`, `CS = 0x23 + 16 = 0x33`
///   (`RPL = 3` in `IA32_STAR[49:48]` prevents `SS = 0x28` with `RPL = 0` on bare-metal CPUs)
pub const fn ia32_star_value() -> u64 {
    (0x0023u64 << 48) | ((KERNEL_CODE_SELECTOR as u64) << 32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchError {
    InvalidTssLimit,
    InvalidSelector,
    InvalidIstIndex,
    InvalidPitFrequency,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct DescriptorTablePointer {
    pub limit: u16,
    pub base: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct Tss64 {
    pub reserved0: u32,
    pub rsp: [u64; 3],
    pub reserved1: u64,
    pub ist: [u64; 7],
    pub reserved2: u64,
    pub reserved3: u16,
    pub iomap_base: u16,
}

impl Default for Tss64 {
    fn default() -> Self {
        Self::new()
    }
}

impl Tss64 {
    pub const fn new() -> Self {
        Self {
            reserved0: 0,
            rsp: [0; 3],
            reserved1: 0,
            ist: [0; 7],
            reserved2: 0,
            reserved3: 0,
            iomap_base: size_of::<Self>() as u16,
        }
    }
}

/// Encode a 64-bit Available TSS system descriptor (16 bytes / two `u64` slots).
///
/// # Verification Contract
/// - `requires`: `limit >= (size_of::<Tss64>() - 1) as u32` (103) and `limit <= 0xF_FFFF`.
/// - `ensures`: returns `[low, high]` matching Intel SDM 64-bit TSS descriptor layout
///   with Present=1, DPL=0, S=0, Type=0x9 (Available 64-bit TSS).
/// - `error`: returns `Err(ArchError::InvalidTssLimit)` when `limit` is out of range.
pub const fn encode_tss_descriptor(base: u64, limit: u32) -> Result<[u64; 2], ArchError> {
    let min_limit = (size_of::<Tss64>() - 1) as u32;
    if limit < min_limit || limit > 0x000F_FFFF {
        return Err(ArchError::InvalidTssLimit);
    }

    let limit_low = (limit & 0xFFFF) as u64;
    let base_low = (base & 0xFFFF) << 16;
    let base_mid = ((base >> 16) & 0xFF) << 32;
    let access = 0x89u64 << 40; // Present=1, DPL=0, S=0, Type=0x9
    let limit_high = (((limit >> 16) & 0xF) as u64) << 48;
    let base_high = ((base >> 24) & 0xFF) << 56;

    let low = limit_low | base_low | base_mid | access | limit_high | base_high;
    let high = base >> 32;
    Ok([low, high])
}

#[repr(C, align(16))]
pub struct Gdt64 {
    entries: [u64; GDT_ENTRY_COUNT],
}

impl Default for Gdt64 {
    fn default() -> Self {
        Self::new()
    }
}

impl Gdt64 {
    pub const fn new() -> Self {
        Self {
            entries: [
                0,
                GDT_KERNEL_CODE_64,
                GDT_KERNEL_DATA_64,
                0,
                0,
                GDT_USER_DATA_64,
                GDT_USER_CODE_64,
            ],
        }
    }

    /// Install a 64-bit TSS descriptor at selector `TSS_SELECTOR` (`0x18`, slots 3..5).
    ///
    /// # Verification Contract
    /// - `requires`: `limit` passes `encode_tss_descriptor`.
    /// - `ensures`: slots 3 and 4 contain the encoded 16-byte TSS descriptor.
    pub fn set_tss(&mut self, base: u64, limit: u32) -> Result<(), ArchError> {
        let [low, high] = encode_tss_descriptor(base, limit)?;
        self.entries[3] = low;
        self.entries[4] = high;
        Ok(())
    }

    pub fn pointer(&self) -> DescriptorTablePointer {
        DescriptorTablePointer {
            limit: (size_of::<Self>() - 1) as u16,
            base: self.entries.as_ptr() as u64,
        }
    }

    pub const fn entry(&self, idx: usize) -> u64 {
        self.entries[idx]
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct IdtEntry {
    pub offset_low: u16,
    pub selector: u16,
    pub ist: u8,
    pub type_attr: u8,
    pub offset_mid: u16,
    pub offset_high: u32,
    pub reserved: u32,
}

impl IdtEntry {
    pub const fn missing() -> Self {
        Self {
            offset_low: 0,
            selector: 0,
            ist: 0,
            type_attr: 0,
            offset_mid: 0,
            offset_high: 0,
            reserved: 0,
        }
    }

    /// Build a 64-bit ring-0 interrupt gate entry.
    ///
    /// # Verification Contract
    /// - `requires`: `selector != 0`, `(selector & 0x3) == 0`, `ist <= 7`.
    /// - `ensures`: `type_attr == 0x8E`, full 64-bit `handler_addr` is preserved across
    ///   `offset_low`, `offset_mid`, and `offset_high`.
    /// - `error`: returns `InvalidSelector` or `InvalidIstIndex` on invalid parameters.
    pub const fn interrupt_gate(
        handler_addr: u64,
        selector: u16,
        ist: u8,
    ) -> Result<Self, ArchError> {
        if selector == 0 || (selector & 0x3) != 0 {
            return Err(ArchError::InvalidSelector);
        }
        if ist > 7 {
            return Err(ArchError::InvalidIstIndex);
        }
        Ok(Self {
            offset_low: handler_addr as u16,
            selector,
            ist,
            type_attr: IDT_INTERRUPT_GATE_ATTR,
            offset_mid: (handler_addr >> 16) as u16,
            offset_high: (handler_addr >> 32) as u32,
            reserved: 0,
        })
    }

    pub const fn handler_addr(&self) -> u64 {
        (self.offset_low as u64)
            | ((self.offset_mid as u64) << 16)
            | ((self.offset_high as u64) << 32)
    }
}

#[repr(C, align(16))]
pub struct Idt64 {
    entries: [IdtEntry; IDT_ENTRY_COUNT],
}

impl Default for Idt64 {
    fn default() -> Self {
        Self::new()
    }
}

impl Idt64 {
    pub const fn new() -> Self {
        Self {
            entries: [IdtEntry::missing(); IDT_ENTRY_COUNT],
        }
    }

    pub fn set_interrupt_gate(
        &mut self,
        vector: u8,
        handler_addr: u64,
        selector: u16,
        ist: u8,
    ) -> Result<(), ArchError> {
        self.entries[vector as usize] = IdtEntry::interrupt_gate(handler_addr, selector, ist)?;
        Ok(())
    }

    pub fn pointer(&self) -> DescriptorTablePointer {
        DescriptorTablePointer {
            limit: (size_of::<Self>() - 1) as u16,
            base: self.entries.as_ptr() as u64,
        }
    }

    pub const fn entry(&self, vector: u8) -> IdtEntry {
        self.entries[vector as usize]
    }
}

/// Compute the 16-bit PIT channel-0 reload divisor for a target tick frequency (Hz).
///
/// # Verification Contract
/// - `requires`: `hz >= 19 && hz <= PIT_BASE_HZ` so the divisor fits in `1..=65535`.
/// - `ensures`: returns `divisor >= 1` approximating `PIT_BASE_HZ / hz`.
/// - `error`: returns `Err(ArchError::InvalidPitFrequency)` when out of range.
pub const fn pit_divisor(hz: u32) -> Result<u16, ArchError> {
    if hz < 19 || hz > PIT_BASE_HZ {
        return Err(ArchError::InvalidPitFrequency);
    }
    let div = PIT_BASE_HZ / hz;
    if div == 0 || div > u16::MAX as u32 {
        return Err(ArchError::InvalidPitFrequency);
    }
    Ok(div as u16)
}

const TLB_MODE_INVLP: u8 = 0;
const TLB_MODE_FLUSH_CACHE: u8 = 1;

/// Requested operation carried by a generation-tagged TLB shootdown transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlbShootdownOp {
    Invlpg(u64),
    FlushCacheAndTlb,
}

#[inline]
const fn pack_ack_state(generation: u32, ack_mask: u32) -> u64 {
    ((generation as u64) << 32) | (ack_mask as u64)
}

#[inline]
const fn unpack_ack_state(state: u64) -> (u32, u32) {
    ((state >> 32) as u32, state as u32)
}

/// Generation-tagged, per-CPU idempotent TLB/cache shootdown protocol state.
///
/// Layout of `ack_state`:
/// - bits `[63:32]`: non-zero transaction generation (`0` means idle / closed)
/// - bits `[31:0]`: per-CPU ACK bitmask (`1 << cpu_id`, idempotent for duplicate/late IPIs)
pub struct TlbShootdownState {
    next_gen: AtomicU32,
    active_gen: AtomicU32,
    mode: AtomicU8,
    va: AtomicU64,
    ack_state: AtomicU64,
}

impl Default for TlbShootdownState {
    fn default() -> Self {
        Self::new()
    }
}

impl TlbShootdownState {
    pub const fn new() -> Self {
        Self {
            next_gen: AtomicU32::new(1),
            active_gen: AtomicU32::new(0),
            mode: AtomicU8::new(TLB_MODE_INVLP),
            va: AtomicU64::new(0),
            ack_state: AtomicU64::new(0),
        }
    }

    fn alloc_gen(&self) -> u32 {
        loop {
            let cur = self.next_gen.load(Ordering::Relaxed);
            let next = if cur == u32::MAX { 1 } else { cur + 1 };
            if self
                .next_gen
                .compare_exchange_weak(cur, next, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                return cur;
            }
        }
    }

    /// Publish a new shootdown transaction and return its non-zero generation ID.
    /// Caller must hold the shootdown initiator lock.
    pub fn begin(&self, op: TlbShootdownOp) -> u32 {
        match op {
            TlbShootdownOp::Invlpg(va) => {
                self.mode.store(TLB_MODE_INVLP, Ordering::Release);
                self.va.store(va, Ordering::Release);
            }
            TlbShootdownOp::FlushCacheAndTlb => {
                self.mode.store(TLB_MODE_FLUSH_CACHE, Ordering::Release);
                self.va.store(0, Ordering::Release);
            }
        }
        let gen = self.alloc_gen();
        self.ack_state
            .store(pack_ack_state(gen, 0), Ordering::Release);
        self.active_gen.store(gen, Ordering::Release);
        gen
    }

    /// Read a consistent snapshot of the currently active transaction, or `None` if idle/racing.
    pub fn current_request(&self) -> Option<(u32, TlbShootdownOp)> {
        let gen = self.active_gen.load(Ordering::Acquire);
        if gen == 0 {
            return None;
        }
        let mode = self.mode.load(Ordering::Acquire);
        let va = self.va.load(Ordering::Acquire);
        if self.active_gen.load(Ordering::Acquire) != gen {
            return None;
        }
        let op = if mode == TLB_MODE_FLUSH_CACHE {
            TlbShootdownOp::FlushCacheAndTlb
        } else {
            TlbShootdownOp::Invlpg(va)
        };
        Some((gen, op))
    }

    /// Record a per-CPU ACK for `gen`. Returns `true` only if `gen` is still active and
    /// `cpu_id` had not already acknowledged it.
    pub fn ack(&self, gen: u32, cpu_id: usize) -> bool {
        if gen == 0 || cpu_id >= 32 {
            return false;
        }
        let bit = 1u32 << cpu_id;
        loop {
            let cur = self.ack_state.load(Ordering::Acquire);
            let (cur_gen, cur_mask) = unpack_ack_state(cur);
            if cur_gen != gen || (cur_mask & bit) != 0 {
                return false;
            }
            let next = pack_ack_state(gen, cur_mask | bit);
            if self
                .ack_state
                .compare_exchange_weak(cur, next, Ordering::Release, Ordering::Acquire)
                .is_ok()
            {
                return true;
            }
        }
    }

    /// Return the number of distinct CPUs that have acknowledged `gen`.
    pub fn ack_count(&self, gen: u32) -> u64 {
        if gen == 0 {
            return 0;
        }
        let (cur_gen, cur_mask) = unpack_ack_state(self.ack_state.load(Ordering::Acquire));
        if cur_gen != gen {
            0
        } else {
            u64::from(cur_mask.count_ones())
        }
    }

    /// Close `gen` on completion, IPI send failure, or timeout so late IPIs cannot ACK it.
    pub fn finish(&self, gen: u32) {
        if gen == 0 {
            return;
        }
        let _ = self
            .active_gen
            .compare_exchange(gen, 0, Ordering::Release, Ordering::Acquire);
        loop {
            let cur = self.ack_state.load(Ordering::Acquire);
            let (cur_gen, _) = unpack_ack_state(cur);
            if cur_gen != gen {
                break;
            }
            if self
                .ack_state
                .compare_exchange_weak(cur, 0, Ordering::Release, Ordering::Acquire)
                .is_ok()
            {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tss_size_and_descriptor_encoding() {
        assert_eq!(size_of::<Tss64>(), 104);
        let base = 0xFFFF_8000_0025_1234u64;
        let limit = (size_of::<Tss64>() - 1) as u32;
        let [low, high] = encode_tss_descriptor(base, limit).unwrap();

        assert_eq!(low & 0xFFFF, limit as u64);
        assert_eq!((low >> 16) & 0xFFFF, 0x1234);
        assert_eq!((low >> 32) & 0xFF, 0x25);
        assert_eq!((low >> 40) & 0xFF, 0x89);
        assert_eq!((low >> 56) & 0xFF, 0x00);
        assert_eq!(high, base >> 32);

        // Negative cases
        assert_eq!(
            encode_tss_descriptor(base, 102),
            Err(ArchError::InvalidTssLimit)
        );
        assert_eq!(
            encode_tss_descriptor(base, 0x10_0000),
            Err(ArchError::InvalidTssLimit)
        );
    }

    #[test]
    fn gdt_installs_tss_at_expected_selector() {
        let mut gdt = Gdt64::new();
        assert_eq!(gdt.entry(0), 0);
        assert_eq!(gdt.entry(1), GDT_KERNEL_CODE_64);
        assert_eq!(gdt.entry(2), GDT_KERNEL_DATA_64);
        gdt.set_tss(0x20_0000, 103).unwrap();
        assert_ne!(gdt.entry(3), 0);
        assert_eq!(gdt.entry(4), 0);
        assert_eq!(gdt.entry(5), GDT_USER_DATA_64);
        assert_eq!(gdt.entry(6), GDT_USER_CODE_64);
        let star = ia32_star_value();
        let sysret_base = (star >> 48) as u16;
        assert_eq!(star, (0x0023u64 << 48) | (0x0008u64 << 32));
        assert_eq!(sysret_base & 3, 3);
        assert_eq!(sysret_base + 8, USER_DATA_SELECTOR);
        assert_eq!(sysret_base + 16, USER_CODE_SELECTOR);
        let ptr = gdt.pointer();
        let limit = ptr.limit;
        assert_eq!(limit as usize, size_of::<Gdt64>() - 1);
    }

    #[test]
    fn idt_interrupt_gate_encoding_and_negative_cases() {
        assert_eq!(size_of::<IdtEntry>(), 16);
        let addr = 0xFFFF_8000_0020_ABCDu64;
        let entry = IdtEntry::interrupt_gate(addr, KERNEL_CODE_SELECTOR, 1).unwrap();
        let sel = entry.selector;
        let ist = entry.ist;
        let attr = entry.type_attr;
        assert_eq!(entry.handler_addr(), addr);
        assert_eq!(sel, KERNEL_CODE_SELECTOR);
        assert_eq!(ist, 1);
        assert_eq!(attr, 0x8E);

        // Negative cases
        assert_eq!(
            IdtEntry::interrupt_gate(addr, 0, 0).err(),
            Some(ArchError::InvalidSelector)
        );
        assert_eq!(
            IdtEntry::interrupt_gate(addr, 0x0B, 0).err(),
            Some(ArchError::InvalidSelector)
        );
        assert_eq!(
            IdtEntry::interrupt_gate(addr, KERNEL_CODE_SELECTOR, 8).err(),
            Some(ArchError::InvalidIstIndex)
        );
    }

    #[test]
    fn pit_divisor_valid_and_negative_cases() {
        assert_eq!(pit_divisor(100), Ok(11_931));
        assert_eq!(pit_divisor(1000), Ok(1_193));
        assert_eq!(pit_divisor(0), Err(ArchError::InvalidPitFrequency));
        assert_eq!(pit_divisor(18), Err(ArchError::InvalidPitFrequency));
        assert_eq!(
            pit_divisor(PIT_BASE_HZ + 1),
            Err(ArchError::InvalidPitFrequency)
        );
    }

    #[test]
    fn tlb_shootdown_tracks_generation_and_rejects_late_or_duplicate_acks() {
        let state = TlbShootdownState::new();
        assert_eq!(state.current_request(), None);

        // Transaction 1: cache+TLB flush times out with only 1 of 3 APs acknowledging.
        let gen1 = state.begin(TlbShootdownOp::FlushCacheAndTlb);
        assert_eq!(
            state.current_request(),
            Some((gen1, TlbShootdownOp::FlushCacheAndTlb))
        );
        assert!(state.ack(gen1, 1));
        assert!(!state.ack(gen1, 1)); // duplicate from same CPU is ignored
        assert_eq!(state.ack_count(gen1), 1);
        state.finish(gen1);

        // Late IPI arriving after timeout sees no active transaction and cannot ACK gen1.
        assert_eq!(state.current_request(), None);
        assert!(!state.ack(gen1, 2));
        assert_eq!(state.ack_count(gen1), 0);

        // Transaction 2: INVLPG starts; a stale ACK from gen1 cannot pollute gen2.
        let gen2 = state.begin(TlbShootdownOp::Invlpg(0x4000));
        assert_ne!(gen1, gen2);
        assert_eq!(
            state.current_request(),
            Some((gen2, TlbShootdownOp::Invlpg(0x4000)))
        );
        assert!(!state.ack(gen1, 2));
        assert_eq!(state.ack_count(gen2), 0);
        assert!(state.ack(gen2, 1));
        assert!(state.ack(gen2, 2));
        assert_eq!(state.ack_count(gen2), 2);
        assert!(!state.ack(gen2, 32)); // out-of-range CPU id rejected
        state.finish(gen2);
    }

    #[test]
    fn tlb_shootdown_generation_wrap_skips_zero() {
        let state = TlbShootdownState::new();
        state.next_gen.store(u32::MAX, Ordering::Relaxed);
        let g1 = state.begin(TlbShootdownOp::Invlpg(0x1000));
        assert_eq!(g1, u32::MAX);
        state.finish(g1);
        let g2 = state.begin(TlbShootdownOp::FlushCacheAndTlb);
        assert_eq!(g2, 1);
        state.finish(g2);
    }
}
