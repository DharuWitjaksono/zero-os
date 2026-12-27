//! Stage 8b-3 kernel-owned, test-only PE32+ loader acceptance harness.
//!
//! Safety boundary (`docs/stage-08b-pe-loader-spec.md` §2.6):
//! - SMEP/SMAP remain explicitly `[DEFER to Stage 10]`.
//! - This module loads ONLY the repository-pinned clean-room synthetic PE32+
//!   fixture verified against literal `STAGE8B_FIXTURE_SHA256`.
//! - No general PE-loading syscall or user-supplied PE path/bytes are exposed.

use crate::ring3_test;
use crate::{read_cr3, write_cr3, PMM};
use core::fmt::Write;
use core::ptr;
use vmm::{
    map_4k, pd_index, pdpt_index, pml4_index, unmap_4k, PageFlags, PageTable, VmmError, ADDR_MASK,
    PAGE_SIZE,
};
use zero_pe::{
    build_stage8b_fixture, sha256_bytes, MappingPlan, MappingPlanError, PagePermissions,
    PageSource, STAGE8B_FIXTURE_SHA256, STAGE8B_IMAGE_BASE, STAGE8B_SIZE_OF_IMAGE,
};

const MAX_IMAGE_PAGES: usize = 8;
const MAX_PT_FRAMES: usize = 16;
const PE_STACK_VA: u64 = 0x0000_0080_0003_0000;
const MSR_IA32_EFER: u32 = 0xC000_0080;
const EFER_NXE: u64 = 1 << 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FaultPoint {
    None,
    ImageAlloc(usize),
    PtAlloc(usize),
    LeafMap(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PeLoadError {
    FixtureHashMismatch,
    NxeDisabled,
    Plan(MappingPlanError),
    UserRangeInvalid,
    InjectedImageAlloc,
    InjectedPtAlloc,
    InjectedLeafMap,
    OutOfImageFrames,
    OutOfPtFrames,
    LedgerFull,
    Vmm(VmmError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RollbackError {
    unmap_failed: usize,
    free_failed: usize,
}

struct LoadLedger {
    mapped_vas: [u64; MAX_IMAGE_PAGES],
    mapped_count: usize,
    image_frames: [u64; MAX_IMAGE_PAGES],
    image_count: usize,
    /// `(parent_table_phys, entry_index, child_pt_phys)` in allocation order.
    pt_frames: [(u64, usize, u64); MAX_PT_FRAMES],
    pt_count: usize,
}

impl LoadLedger {
    const fn new() -> Self {
        Self {
            mapped_vas: [0; MAX_IMAGE_PAGES],
            mapped_count: 0,
            image_frames: [0; MAX_IMAGE_PAGES],
            image_count: 0,
            pt_frames: [(0, 0, 0); MAX_PT_FRAMES],
            pt_count: 0,
        }
    }

    fn push_image_frame(&mut self, phys: u64) -> Result<(), PeLoadError> {
        if self.image_count >= MAX_IMAGE_PAGES {
            return Err(PeLoadError::LedgerFull);
        }
        self.image_frames[self.image_count] = phys;
        self.image_count += 1;
        Ok(())
    }

    fn push_mapped_va(&mut self, va: u64) -> Result<(), PeLoadError> {
        if self.mapped_count >= MAX_IMAGE_PAGES {
            return Err(PeLoadError::LedgerFull);
        }
        self.mapped_vas[self.mapped_count] = va;
        self.mapped_count += 1;
        Ok(())
    }

    fn push_pt_frame(
        &mut self,
        parent_phys: u64,
        idx: usize,
        child_phys: u64,
    ) -> Result<(), PeLoadError> {
        if self.pt_count >= MAX_PT_FRAMES {
            return Err(PeLoadError::LedgerFull);
        }
        self.pt_frames[self.pt_count] = (parent_phys, idx, child_phys);
        self.pt_count += 1;
        Ok(())
    }

    /// Transactional rollback: unmap installed leaves, free image frames, then
    /// unlink and reclaim intermediate page-table frames in reverse allocation order.
    unsafe fn rollback(&mut self, pml4_phys: u64) -> Result<(), RollbackError> {
        let mut pmm = PMM.lock();
        let mut p2v = |phys: u64| phys as *mut PageTable;
        let mut unmap_failed = 0usize;
        let mut free_failed = 0usize;

        while self.mapped_count > 0 {
            self.mapped_count -= 1;
            let va = self.mapped_vas[self.mapped_count];
            if unmap_4k(pml4_phys, va, &mut p2v).is_err() {
                unmap_failed += 1;
            }
        }

        while self.image_count > 0 {
            self.image_count -= 1;
            let phys = self.image_frames[self.image_count];
            if pmm.free_frame(phys).is_err() {
                free_failed += 1;
            }
        }

        while self.pt_count > 0 {
            self.pt_count -= 1;
            let (parent_phys, idx, child_phys) = self.pt_frames[self.pt_count];
            let parent = &mut *(parent_phys as *mut PageTable);
            parent.entries[idx].clear();
            if pmm.free_frame(child_phys).is_err() {
                free_failed += 1;
            }
        }

        if unmap_failed == 0 && free_failed == 0 {
            Ok(())
        } else {
            Err(RollbackError {
                unmap_failed,
                free_failed,
            })
        }
    }
}

#[inline]
unsafe fn rdmsr(msr: u32) -> u64 {
    let low: u32;
    let high: u32;
    core::arch::asm!(
        "rdmsr",
        in("ecx") msr,
        out("eax") low,
        out("edx") high,
        options(nomem, nostack, preserves_flags)
    );
    ((high as u64) << 32) | (low as u64)
}

#[inline]
fn permissions_to_flags(perms: PagePermissions) -> u64 {
    match perms {
        PagePermissions::Rx => PageFlags::USER_ACCESSIBLE,
        PagePermissions::RoNx => PageFlags::USER_ACCESSIBLE | PageFlags::NO_EXECUTE,
        PagePermissions::RwNx => {
            PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE | PageFlags::NO_EXECUTE
        }
    }
}

/// Allocate missing intermediate page-table frames (`PDPT`, `PD`, `PT`) into `ledger`
/// so failed-load rollback can unlink and reclaim every intermediate table deterministically.
unsafe fn ensure_user_pt_chain(
    pml4_phys: u64,
    va: u64,
    fault: FaultPoint,
    pt_alloc_counter: &mut usize,
    ledger: &mut LoadLedger,
) -> Result<(), PeLoadError> {
    let indices = [pml4_index(va), pdpt_index(va), pd_index(va)];
    let intermediate_flags = PageFlags::PRESENT | PageFlags::WRITABLE | PageFlags::USER_ACCESSIBLE;
    let mut table_phys = pml4_phys;

    for idx in indices {
        let table = &mut *(table_phys as *mut PageTable);
        if !table.entries[idx].is_present() {
            *pt_alloc_counter += 1;
            if fault == FaultPoint::PtAlloc(*pt_alloc_counter) {
                return Err(PeLoadError::InjectedPtAlloc);
            }
            let child_phys = {
                let mut pmm = PMM.lock();
                pmm.alloc_frame().ok_or(PeLoadError::OutOfPtFrames)?
            };
            ptr::write_bytes(child_phys as *mut u8, 0, PAGE_SIZE as usize);
            table.entries[idx].set(child_phys, intermediate_flags);
            if let Err(e) = ledger.push_pt_frame(table_phys, idx, child_phys) {
                table.entries[idx].clear();
                let _ = PMM.lock().free_frame(child_phys);
                return Err(e);
            }
            table_phys = child_phys;
        } else {
            table_phys = table.entries[idx].phys_addr();
        }
    }
    Ok(())
}

/// Clone `kernel_pml4[0]` into a fresh PML4 frame so `PML4[1..256)` starts completely empty.
unsafe fn alloc_private_pml4(kernel_pml4: u64) -> u64 {
    let pe_pml4 = PMM
        .lock()
        .alloc_frame()
        .expect("PMM alloc private pe_pml4 failed");
    ptr::write_bytes(pe_pml4 as *mut u8, 0, PAGE_SIZE as usize);
    let src = &*(kernel_pml4 as *const PageTable);
    let dst = &mut *(pe_pml4 as *mut PageTable);
    dst.entries[0] = src.entries[0];
    pe_pml4
}

unsafe fn free_private_pml4(pe_pml4: u64) {
    PMM.lock()
        .free_frame(pe_pml4)
        .expect("PMM free private pe_pml4 failed");
}

unsafe fn load_stage8b_image(
    pml4_phys: u64,
    fixture: &[u8],
    fault: FaultPoint,
    ledger: &mut LoadLedger,
) -> Result<u64, PeLoadError> {
    if sha256_bytes(fixture) != STAGE8B_FIXTURE_SHA256 {
        return Err(PeLoadError::FixtureHashMismatch);
    }
    if (rdmsr(MSR_IA32_EFER) & EFER_NXE) == 0 {
        return Err(PeLoadError::NxeDisabled);
    }
    if !ring3_test::validate_user_range(STAGE8B_IMAGE_BASE, STAGE8B_SIZE_OF_IMAGE as u64) {
        return Err(PeLoadError::UserRangeInvalid);
    }

    let plan = MappingPlan::build(fixture).map_err(PeLoadError::Plan)?;
    let mut img_alloc_idx = 0usize;
    let mut pt_alloc_idx = 0usize;
    let mut leaf_map_idx = 0usize;

    for page in plan.pages() {
        img_alloc_idx += 1;
        if fault == FaultPoint::ImageAlloc(img_alloc_idx) {
            return Err(PeLoadError::InjectedImageAlloc);
        }

        let frame_phys = {
            let mut pmm = PMM.lock();
            pmm.alloc_frame().ok_or(PeLoadError::OutOfImageFrames)?
        };
        if let Err(e) = ledger.push_image_frame(frame_phys) {
            let _ = PMM.lock().free_frame(frame_phys);
            return Err(e);
        }

        // Zero complete 4 KiB frame before copying validated raw bytes.
        ptr::write_bytes(frame_phys as *mut u8, 0, PAGE_SIZE as usize);
        if let PageSource::RawCopy { offset, len } = page.source {
            ptr::copy_nonoverlapping(fixture.as_ptr().add(offset), frame_phys as *mut u8, len);
        }

        ensure_user_pt_chain(pml4_phys, page.va, fault, &mut pt_alloc_idx, ledger)?;

        leaf_map_idx += 1;
        if fault == FaultPoint::LeafMap(leaf_map_idx) {
            return Err(PeLoadError::InjectedLeafMap);
        }

        let flags = permissions_to_flags(page.permissions);
        let mut no_alloc = || -> Option<u64> { None };
        let mut p2v = |phys: u64| phys as *mut PageTable;
        map_4k(
            pml4_phys,
            page.va,
            frame_phys,
            flags,
            &mut no_alloc,
            &mut p2v,
        )
        .map_err(PeLoadError::Vmm)?;
        ledger.push_mapped_va(page.va)?;
    }

    Ok(plan.entry_point_va())
}

/// Run the full Stage 8b-3 acceptance suite:
/// 1. Deterministic Nth-failure rollback fault-injection matrix (image alloc, PT alloc, leaf map).
/// 2. Live Ring 3 execution of the hash-locked synthetic PE32+ image exiting via `SyscallNumber::Exit = 4`.
/// 3. Full frame reclamation check (`pmm.free_frames() == baseline`).
pub fn run_pe_loader_self_test() {
    let fixture = build_stage8b_fixture();
    let kernel_pml4 = unsafe { read_cr3() & ADDR_MASK };

    let cases: [(FaultPoint, PeLoadError); 9] = [
        (FaultPoint::ImageAlloc(1), PeLoadError::InjectedImageAlloc),
        (FaultPoint::ImageAlloc(2), PeLoadError::InjectedImageAlloc),
        (FaultPoint::ImageAlloc(3), PeLoadError::InjectedImageAlloc),
        (FaultPoint::PtAlloc(1), PeLoadError::InjectedPtAlloc),
        (FaultPoint::PtAlloc(2), PeLoadError::InjectedPtAlloc),
        (FaultPoint::PtAlloc(3), PeLoadError::InjectedPtAlloc),
        (FaultPoint::LeafMap(1), PeLoadError::InjectedLeafMap),
        (FaultPoint::LeafMap(2), PeLoadError::InjectedLeafMap),
        (FaultPoint::LeafMap(3), PeLoadError::InjectedLeafMap),
    ];

    for (fault, expected_err) in cases {
        let baseline = PMM.lock().free_frames();
        let pe_pml4 = unsafe { alloc_private_pml4(kernel_pml4) };
        let mut ledger = LoadLedger::new();
        let res = unsafe { load_stage8b_image(pe_pml4, &fixture, fault, &mut ledger) };
        assert_eq!(res, Err(expected_err), "fault {:?} error mismatch", fault);
        let rb = unsafe { ledger.rollback(pe_pml4) };
        assert_eq!(rb, Ok(()), "fault {:?} rollback failed", fault);
        unsafe { free_private_pml4(pe_pml4) };
        assert_eq!(
            PMM.lock().free_frames(),
            baseline,
            "PMM frame leak detected after fault {:?}",
            fault
        );
    }

    let _ = writeln!(
        crate::serial::SerialPort,
        "PE8B3_ROLLBACK: injected={} leaked=0 ok",
        cases.len()
    );

    // Success path: load fixture + Ring 3 user stack, execute in CPL=3, exit via syscall RAX=4.
    let baseline = PMM.lock().free_frames();
    let pe_pml4 = unsafe { alloc_private_pml4(kernel_pml4) };
    let mut ledger = LoadLedger::new();
    let entry_va = unsafe { load_stage8b_image(pe_pml4, &fixture, FaultPoint::None, &mut ledger) }
        .expect("Stage 8b-3 synthetic PE32+ fixture load failed");

    let stack_phys = PMM
        .lock()
        .alloc_frame()
        .expect("PMM alloc PE32+ stack frame failed");
    unsafe {
        ptr::write_bytes(stack_phys as *mut u8, 0, PAGE_SIZE as usize);
        ledger
            .push_image_frame(stack_phys)
            .expect("ledger image frame full");
        let mut pt_dummy = 0usize;
        ensure_user_pt_chain(
            pe_pml4,
            PE_STACK_VA,
            FaultPoint::None,
            &mut pt_dummy,
            &mut ledger,
        )
        .expect("PE32+ stack PT chain failed");
        let mut no_alloc = || -> Option<u64> { None };
        let mut p2v = |phys: u64| phys as *mut PageTable;
        map_4k(
            pe_pml4,
            PE_STACK_VA,
            stack_phys,
            PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
            &mut no_alloc,
            &mut p2v,
        )
        .expect("map PE32+ stack failed");
        ledger
            .push_mapped_va(PE_STACK_VA)
            .expect("ledger mapped va full");

        write_cr3(pe_pml4);
        ring3_test::run_ring3_pe_entry(entry_va, PE_STACK_VA + PAGE_SIZE);
        write_cr3(kernel_pml4);

        let rb = ledger.rollback(pe_pml4);
        assert_eq!(rb, Ok(()), "post-exec PE32+ cleanup failed");
        free_private_pml4(pe_pml4);
    }

    assert_eq!(
        PMM.lock().free_frames(),
        baseline,
        "PMM frame leak detected after Stage 8b-3 Ring 3 execution"
    );

    let _ = writeln!(
        crate::serial::SerialPort,
        "PE8B3: fixture_sha256=ok nxe=true ring3_exit=4 rollback_cases={} leaked=0 ok",
        cases.len()
    );
}
