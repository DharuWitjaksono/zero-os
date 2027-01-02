#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use boot_info::{MemoryRegion, MemoryRegionKind};

pub const PAGE_SIZE: u64 = 4096;
pub const LOW_MEM_RESERVE_END: u64 = 0x10_0000; // Reserve the first 1 MiB (BIOS/real-mode)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PmmError {
    UnalignedAddress,
    OutOfRange,
    DoubleFree,
    NotTracked,
    ReservedFrame,
}

/// 4 KiB frame-based bitmap Physical Memory Manager (PMM).
///
/// Bit convention:
/// - `free_bitmap`: `1` = free frame (usable and unallocated), `0` = allocated / reserved / outside range
/// - `usable_bitmap`: `1` = usable frame from UEFI memory map (above 1 MiB)
/// - `reserved_bitmap`: `1` = frame reserved via `reserve_range()` (must never be freed via `free_frame()`)
///
/// Use `WORDS = 16_384` (384 KiB in `.bss` across the three bitmaps) to cover 4 GiB of physical RAM.
pub struct BitmapPmm<const WORDS: usize> {
    free_bitmap: [u64; WORDS],
    usable_bitmap: [u64; WORDS],
    reserved_bitmap: [u64; WORDS],
    total_usable: usize,
    free_count: usize,
}

impl<const WORDS: usize> Default for BitmapPmm<WORDS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const WORDS: usize> BitmapPmm<WORDS> {
    pub const MAX_FRAMES: usize = WORDS * 64;

    pub const fn new() -> Self {
        Self {
            free_bitmap: [0; WORDS],
            usable_bitmap: [0; WORDS],
            reserved_bitmap: [0; WORDS],
            total_usable: 0,
            free_count: 0,
        }
    }

    #[inline]
    pub const fn total_usable_frames(&self) -> usize {
        self.total_usable
    }

    #[inline]
    pub const fn free_frames(&self) -> usize {
        self.free_count
    }

    #[inline]
    pub const fn allocated_frames(&self) -> usize {
        self.total_usable.saturating_sub(self.free_count)
    }

    /// Initialize the bitmap from the UEFI `MemoryRegion` handoff slice.
    pub fn init_from_regions(&mut self, regions: &[MemoryRegion]) {
        self.free_bitmap = [0; WORDS];
        self.usable_bitmap = [0; WORDS];
        self.reserved_bitmap = [0; WORDS];
        self.total_usable = 0;
        self.free_count = 0;

        for region in regions {
            if region.kind != MemoryRegionKind::Usable || region.page_count == 0 {
                continue;
            }
            let start_frame = (region.phys_start / PAGE_SIZE) as usize;
            let end_frame = start_frame
                .saturating_add(region.page_count as usize)
                .min(Self::MAX_FRAMES);
            for frame in start_frame..end_frame {
                let addr = (frame as u64) * PAGE_SIZE;
                if addr < LOW_MEM_RESERVE_END {
                    continue;
                }
                self.mark_usable_and_free(frame);
            }
        }
    }

    /// Mark the physical address range `[start_addr, end_addr)` as reserved/in-use
    /// (e.g., kernel image, boot stack, `BootInfo`, or `MemoryRegion` array).
    pub fn reserve_range(&mut self, start_addr: u64, end_addr: u64) {
        if end_addr <= start_addr {
            return;
        }
        let start_frame = (start_addr / PAGE_SIZE) as usize;
        let end_frame = (end_addr.saturating_add(PAGE_SIZE - 1) / PAGE_SIZE) as usize;
        let clamped_end = end_frame.min(Self::MAX_FRAMES);
        for frame in start_frame..clamped_end {
            self.mark_used(frame);
        }
    }

    /// Alokasikan satu frame fisik 4 KiB.
    pub fn alloc_frame(&mut self) -> Option<u64> {
        for (word_idx, word) in self.free_bitmap.iter_mut().enumerate() {
            if *word != 0 {
                let bit = word.trailing_zeros() as usize;
                *word &= !(1u64 << bit);
                self.free_count -= 1;
                let frame = word_idx * 64 + bit;
                return Some((frame as u64) * PAGE_SIZE);
            }
        }
        None
    }

    /// Release a previously allocated 4 KiB physical frame back to the free pool.
    pub fn free_frame(&mut self, phys_addr: u64) -> Result<(), PmmError> {
        if (phys_addr & (PAGE_SIZE - 1)) != 0 {
            return Err(PmmError::UnalignedAddress);
        }
        let frame = (phys_addr / PAGE_SIZE) as usize;
        if frame >= Self::MAX_FRAMES {
            return Err(PmmError::OutOfRange);
        }
        let word_idx = frame / 64;
        let mask = 1u64 << (frame % 64);
        if (self.reserved_bitmap[word_idx] & mask) != 0 {
            return Err(PmmError::ReservedFrame);
        }
        if (self.usable_bitmap[word_idx] & mask) == 0 {
            return Err(PmmError::NotTracked);
        }
        if (self.free_bitmap[word_idx] & mask) != 0 {
            return Err(PmmError::DoubleFree);
        }
        self.free_bitmap[word_idx] |= mask;
        self.free_count += 1;
        Ok(())
    }

    fn mark_usable_and_free(&mut self, frame: usize) {
        let word_idx = frame / 64;
        let mask = 1u64 << (frame % 64);
        if (self.usable_bitmap[word_idx] & mask) == 0 {
            self.usable_bitmap[word_idx] |= mask;
            self.free_bitmap[word_idx] |= mask;
            self.total_usable += 1;
            self.free_count += 1;
        }
    }

    fn mark_used(&mut self, frame: usize) {
        let word_idx = frame / 64;
        let mask = 1u64 << (frame % 64);
        self.reserved_bitmap[word_idx] |= mask;
        if (self.free_bitmap[word_idx] & mask) != 0 {
            self.free_bitmap[word_idx] &= !mask;
            self.free_count -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(phys_start: u64, page_count: u64, kind: MemoryRegionKind) -> MemoryRegion {
        MemoryRegion {
            phys_start,
            page_count,
            kind,
            _reserved: 0,
        }
    }

    #[test]
    fn init_skips_low_mem_and_non_usable() {
        let mut pmm: BitmapPmm<16> = BitmapPmm::new(); // 1024 frame = 4 MiB
        let regions = [
            reg(0x0, 256, MemoryRegionKind::Usable), // 0..1 MiB (diabaikan)
            reg(0x10_0000, 16, MemoryRegionKind::Reserved), // reserved
            reg(0x11_0000, 8, MemoryRegionKind::Usable), // 8 frame
            reg(0x20_0000, 4, MemoryRegionKind::FrameBuffer), // framebuffer
        ];
        pmm.init_from_regions(&regions);
        assert_eq!(pmm.total_usable_frames(), 8);
        assert_eq!(pmm.free_frames(), 8);
        assert_eq!(pmm.allocated_frames(), 0);
    }

    #[test]
    fn alloc_reserve_and_free_roundtrip() {
        let mut pmm: BitmapPmm<16> = BitmapPmm::new();
        let regions = [reg(0x20_0000, 4, MemoryRegionKind::Usable)];
        pmm.init_from_regions(&regions);
        pmm.reserve_range(0x20_0000, 0x20_2000); // reserve 2 frame pertama
        assert_eq!(pmm.free_frames(), 2);

        let a = pmm.alloc_frame().unwrap();
        let b = pmm.alloc_frame().unwrap();
        assert_eq!(a, 0x20_2000);
        assert_eq!(b, 0x20_3000);
        assert_eq!(pmm.alloc_frame(), None);

        assert_eq!(pmm.free_frame(a), Ok(()));
        assert_eq!(pmm.free_frames(), 1);
        assert_eq!(pmm.alloc_frame(), Some(a));
    }

    #[test]
    fn rejects_invalid_frees() {
        let mut pmm: BitmapPmm<16> = BitmapPmm::new();
        let regions = [reg(0x20_0000, 2, MemoryRegionKind::Usable)];
        pmm.init_from_regions(&regions);

        assert_eq!(pmm.free_frame(0x20_0001), Err(PmmError::UnalignedAddress));
        assert_eq!(pmm.free_frame(0x80_0000), Err(PmmError::OutOfRange));
        assert_eq!(pmm.free_frame(0x20_4000), Err(PmmError::NotTracked));
        assert_eq!(pmm.free_frame(0x20_0000), Err(PmmError::DoubleFree));
    }

    #[test]
    fn rejects_freeing_reserved_frame_within_usable_range() {
        let mut pmm: BitmapPmm<16> = BitmapPmm::new();
        let regions = [reg(0x20_0000, 4, MemoryRegionKind::Usable)];
        pmm.init_from_regions(&regions);
        pmm.reserve_range(0x20_0000, 0x20_2000);
        assert_eq!(pmm.free_frames(), 2);

        assert_eq!(pmm.free_frame(0x20_0000), Err(PmmError::ReservedFrame));
        assert_eq!(pmm.free_frame(0x20_1000), Err(PmmError::ReservedFrame));
        assert_eq!(pmm.free_frames(), 2);

        let a = pmm.alloc_frame().unwrap();
        assert_eq!(a, 0x20_2000);
        assert_eq!(pmm.free_frame(a), Ok(()));
        assert_eq!(pmm.free_frames(), 2);
    }

    #[test]
    fn real_multi_word_exhaustion_returns_none_and_recovers() {
        let mut pmm: BitmapPmm<8> = BitmapPmm::new(); // 512 frames max
        let regions = [reg(0x10_0000, 128, MemoryRegionKind::Usable)];
        pmm.init_from_regions(&regions);
        assert_eq!(pmm.free_frames(), 128);

        let mut allocated = [0u64; 128];
        for slot in &mut allocated {
            *slot = pmm.alloc_frame().expect("frame must be available");
        }
        assert_eq!(pmm.free_frames(), 0);
        assert_eq!(pmm.allocated_frames(), 128);
        assert_eq!(pmm.alloc_frame(), None);

        for &addr in allocated.iter().rev() {
            assert_eq!(pmm.free_frame(addr), Ok(()));
        }
        assert_eq!(pmm.free_frames(), 128);
        assert_eq!(pmm.allocated_frames(), 0);
    }
}
