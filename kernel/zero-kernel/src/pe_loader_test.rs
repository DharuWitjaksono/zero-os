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
    clone_kernel_pml4, map_4k, pd_index, pdpt_index, pml4_index, translate_entry, unmap_4k,
    PageFlags, PageTable, VmmError, ADDR_MASK, PAGE_SIZE,
};
use zero_pe::{
    build_stage8b_fixture, sha256_bytes, MappingPlan, MappingPlanError, PagePermissions,
    PageSource, STAGE8B_EXIT_STUB, STAGE8B_FIXTURE_SHA256, STAGE8B_IMAGE_BASE,
    STAGE8B_SIZE_OF_IMAGE,
};

const MAX_IMAGE_PAGES: usize = 8;
const MAX_PT_FRAMES: usize = 16;
const PE_STACK_VA: u64 = 0x0000_0080_0003_0000;
const PE_PROBE_VA: u64 = 0x0000_0080_0004_0000;
const PE_RDATA_VA: u64 = STAGE8B_IMAGE_BASE + 0x2000;
const PE_DATA_VA: u64 = STAGE8B_IMAGE_BASE + 0x3000;
const MSR_IA32_EFER: u32 = 0xC000_0080;
const EFER_NXE: u64 = 1 << 11;
const SENTINEL_VALUE: u64 = 0x5A45_524F_3842_3321;

static mut ROLLBACK_SENTINEL: u64 = SENTINEL_VALUE;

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

    /// Transactional rollback: unmap installed leaves, and only when every unmap
    /// succeeds, free image frames and unlink/reclaim intermediate page-table frames
    /// in reverse allocation order. On unmap failure (fail-safe policy), frames that
    /// may still be mapped are intentionally retained rather than freed.
    unsafe fn rollback(&mut self, pml4_phys: u64) -> Result<(), RollbackError> {
        self.rollback_inner(pml4_phys, false)
    }

    unsafe fn rollback_inner(
        &mut self,
        pml4_phys: u64,
        simulate_unmap_failure: bool,
    ) -> Result<(), RollbackError> {
        let mut p2v = |phys: u64| phys as *mut PageTable;
        let mut unmap_failed = 0usize;
        let mut free_failed = 0usize;

        while self.mapped_count > 0 {
            self.mapped_count -= 1;
            let va = self.mapped_vas[self.mapped_count];
            let unmap_res = if simulate_unmap_failure {
                Err(VmmError::NotMapped)
            } else {
                unmap_4k(pml4_phys, va, &mut p2v)
            };
            if unmap_res.is_err() {
                unmap_failed += 1;
            }
        }

        // Fail-safe: never return frames to PMM if any unmap failed.
        if unmap_failed > 0 {
            return Err(RollbackError {
                unmap_failed,
                free_failed: 0,
            });
        }

        let mut pmm = PMM.lock();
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

        if free_failed == 0 {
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

/// Clone kernel-owned PML4 entries (`PML4[0]` and `PML4[256..512]`) into a fresh
/// PML4 frame via `vmm::clone_kernel_pml4` so `PML4[1..256)` starts empty.
unsafe fn alloc_private_pml4(kernel_pml4: u64) -> u64 {
    let pe_pml4 = PMM
        .lock()
        .alloc_frame()
        .expect("PMM alloc private pe_pml4 failed");
    let mut p2v = |phys: u64| phys as *mut PageTable;
    clone_kernel_pml4(kernel_pml4, pe_pml4, &mut p2v).expect("clone_kernel_pml4 failed");
    pe_pml4
}

fn validate_extra_user_page(va: u64) -> Result<(), PeLoadError> {
    if (va & (PAGE_SIZE - 1)) != 0 {
        return Err(PeLoadError::UserRangeInvalid);
    }
    if !ring3_test::validate_user_range(va, PAGE_SIZE) {
        return Err(PeLoadError::UserRangeInvalid);
    }
    let page_end = va
        .checked_add(PAGE_SIZE)
        .ok_or(PeLoadError::UserRangeInvalid)?;
    let img_end = STAGE8B_IMAGE_BASE
        .checked_add(STAGE8B_SIZE_OF_IMAGE as u64)
        .ok_or(PeLoadError::UserRangeInvalid)?;
    if va < img_end && STAGE8B_IMAGE_BASE < page_end {
        return Err(PeLoadError::UserRangeInvalid);
    }
    Ok(())
}

unsafe fn map_transactional_user_page(
    pml4_phys: u64,
    va: u64,
    flags: u64,
    ledger: &mut LoadLedger,
) -> Result<u64, PeLoadError> {
    validate_extra_user_page(va)?;
    let phys = {
        let mut pmm = PMM.lock();
        pmm.alloc_frame().ok_or(PeLoadError::OutOfImageFrames)?
    };
    if let Err(e) = ledger.push_image_frame(phys) {
        let _ = PMM.lock().free_frame(phys);
        return Err(e);
    }
    ptr::write_bytes(phys as *mut u8, 0, PAGE_SIZE as usize);
    ensure_user_pt_chain(pml4_phys, va, FaultPoint::None, &mut 0usize, ledger)?;
    let mut no_alloc = || -> Option<u64> { None };
    let mut p2v = |p: u64| p as *mut PageTable;
    map_4k(pml4_phys, va, phys, flags, &mut no_alloc, &mut p2v).map_err(PeLoadError::Vmm)?;
    ledger.push_mapped_va(va)?;
    Ok(phys)
}

unsafe fn assert_rolled_back_state(pe_pml4: u64, mapped_vas: &[u64], pt_entries: &[(u64, usize)]) {
    let mut p2v = |phys: u64| phys as *mut PageTable;
    for &va in mapped_vas {
        assert!(
            translate_entry(pe_pml4, va, &mut p2v).is_none(),
            "VA 0x{:x} still mapped after rollback",
            va
        );
    }
    for &(parent_phys, idx) in pt_entries {
        let parent = &*(parent_phys as *const PageTable);
        assert!(
            !parent.entries[idx].is_present(),
            "parent PT entry ({:x}[{}]) still present after rollback",
            parent_phys,
            idx
        );
    }
}

unsafe fn verify_loaded_ptes_and_bytes(pe_pml4: u64, fixture: &[u8]) {
    let plan = MappingPlan::build(fixture).expect("MappingPlan must succeed");
    let mut p2v = |phys: u64| phys as *mut PageTable;

    for page in plan.pages() {
        let entry = translate_entry(pe_pml4, page.va, &mut p2v)
            .expect("mapped page entry missing after load");
        let flags = entry.flags();
        let expect_flags = permissions_to_flags(page.permissions) | PageFlags::PRESENT;
        let check_mask = PageFlags::PRESENT
            | PageFlags::USER_ACCESSIBLE
            | PageFlags::WRITABLE
            | PageFlags::NO_EXECUTE;
        assert_eq!(
            flags & check_mask,
            expect_flags & check_mask,
            "leaf PTE flag mismatch at VA 0x{:x}",
            page.va
        );

        let frame = core::slice::from_raw_parts(entry.phys_addr() as *const u8, PAGE_SIZE as usize);
        match page.va {
            va if va == STAGE8B_IMAGE_BASE + 0x1000 => {
                assert_eq!(&frame[..STAGE8B_EXIT_STUB.len()], &STAGE8B_EXIT_STUB);
                assert!(frame[STAGE8B_EXIT_STUB.len()..].iter().all(|&b| b == 0));
            }
            PE_RDATA_VA => {
                assert_eq!(&frame[..4], b"ZPE8");
                assert!(frame[4..].iter().all(|&b| b == 0));
            }
            PE_DATA_VA => {
                assert!(frame.iter().all(|&b| b == 0));
            }
            _ => panic!("unexpected mapped VA 0x{:x} in Stage 8b-3 fixture", page.va),
        }
    }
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

        let mut vas_snapshot = [0u64; MAX_IMAGE_PAGES];
        let vas_len = ledger.mapped_count;
        vas_snapshot[..vas_len].copy_from_slice(&ledger.mapped_vas[..vas_len]);
        let mut pts_snapshot = [(0u64, 0usize); MAX_PT_FRAMES];
        let pts_len = ledger.pt_count;
        for (i, slot) in pts_snapshot.iter_mut().enumerate().take(pts_len) {
            *slot = (ledger.pt_frames[i].0, ledger.pt_frames[i].1);
        }

        let rb = unsafe { ledger.rollback(pe_pml4) };
        assert_eq!(rb, Ok(()), "fault {:?} rollback failed", fault);
        unsafe {
            assert_rolled_back_state(pe_pml4, &vas_snapshot[..vas_len], &pts_snapshot[..pts_len]);
            free_private_pml4(pe_pml4);
        }
        assert_eq!(
            PMM.lock().free_frames(),
            baseline,
            "PMM frame leak detected after fault {:?}",
            fault
        );
        assert_eq!(
            unsafe { core::ptr::read_volatile(core::ptr::addr_of!(ROLLBACK_SENTINEL)) },
            SENTINEL_VALUE,
            "kernel sentinel corrupted after rollback"
        );
    }

    // A-18: Rollback-failure fail-safe check (simulated unmap error must NOT free frames).
    {
        let baseline = PMM.lock().free_frames();
        let pe_pml4 = unsafe { alloc_private_pml4(kernel_pml4) };
        let mut ledger = LoadLedger::new();
        let _ =
            unsafe { load_stage8b_image(pe_pml4, &fixture, FaultPoint::LeafMap(2), &mut ledger) };
        let pre_rollback_free = PMM.lock().free_frames();
        let rb_err = unsafe { ledger.rollback_inner(pe_pml4, true) };
        assert_eq!(
            rb_err,
            Err(RollbackError {
                unmap_failed: 1,
                free_failed: 0
            }),
            "fail-safe rollback must report unmap failure"
        );
        assert_eq!(
            PMM.lock().free_frames(),
            pre_rollback_free,
            "fail-safe rollback must NOT free frames after unmap failure"
        );
        // Now cleanly roll back the remaining tracked image/PT frames using real unmap.
        let mut cleanup = LoadLedger::new();
        cleanup.mapped_vas[0] = STAGE8B_IMAGE_BASE + 0x1000;
        cleanup.mapped_count = 1;
        cleanup.image_frames = ledger.image_frames;
        cleanup.image_count = ledger.image_count;
        cleanup.pt_frames = ledger.pt_frames;
        cleanup.pt_count = ledger.pt_count;
        assert_eq!(unsafe { cleanup.rollback(pe_pml4) }, Ok(()));
        unsafe { free_private_pml4(pe_pml4) };
        assert_eq!(PMM.lock().free_frames(), baseline);
    }

    // A-19 / A-29: Force a real vmm::map_4k AlreadyMapped error after the code page maps;
    // the loader ledger must unmap/free only its own progress and preserve the sentinel mapping.
    // Pre-map PE_RDATA_VA directly (bypassing validate_extra_user_page, which intentionally rejects
    // image-overlapping extra pages like stack/probe) to force a real VmmError::AlreadyMapped.
    {
        let baseline = PMM.lock().free_frames();
        let pe_pml4 = unsafe { alloc_private_pml4(kernel_pml4) };
        let mut sentinel_ledger = LoadLedger::new();
        let sentinel_phys = PMM
            .lock()
            .alloc_frame()
            .expect("PMM alloc PE_RDATA_VA sentinel failed");
        unsafe {
            ptr::write_bytes(sentinel_phys as *mut u8, 0, PAGE_SIZE as usize);
            sentinel_ledger
                .push_image_frame(sentinel_phys)
                .expect("sentinel ledger image full");
            ensure_user_pt_chain(
                pe_pml4,
                PE_RDATA_VA,
                FaultPoint::None,
                &mut 0usize,
                &mut sentinel_ledger,
            )
            .expect("sentinel PT chain failed");
            let mut no_alloc = || -> Option<u64> { None };
            let mut p2v = |p: u64| p as *mut PageTable;
            map_4k(
                pe_pml4,
                PE_RDATA_VA,
                sentinel_phys,
                PageFlags::USER_ACCESSIBLE | PageFlags::NO_EXECUTE,
                &mut no_alloc,
                &mut p2v,
            )
            .expect("pre-map PE_RDATA_VA sentinel failed");
            sentinel_ledger
                .push_mapped_va(PE_RDATA_VA)
                .expect("sentinel ledger mapped va full");
        }

        let mut ledger = LoadLedger::new();
        let res = unsafe { load_stage8b_image(pe_pml4, &fixture, FaultPoint::None, &mut ledger) };
        assert_eq!(
            res,
            Err(PeLoadError::Vmm(VmmError::AlreadyMapped)),
            "real map_4k AlreadyMapped error must propagate"
        );
        // The code page must already be mapped and the colliding .rdata frame allocated:
        // this proves the error occurs after partial loader progress, not in a preflight shortcut.
        assert_eq!(
            ledger.mapped_count, 1,
            "expected one image page mapped before collision"
        );
        assert_eq!(
            ledger.image_count, 2,
            "expected both code and colliding .rdata frames allocated"
        );
        unsafe {
            assert_eq!(ledger.rollback(pe_pml4), Ok(()));
            let mut p2v = |p: u64| p as *mut PageTable;
            assert!(
                translate_entry(pe_pml4, STAGE8B_IMAGE_BASE + 0x1000, &mut p2v).is_none(),
                "loader rollback left its successfully mapped code page installed"
            );
            let sentinel_entry = translate_entry(pe_pml4, PE_RDATA_VA, &mut p2v)
                .expect("loader rollback removed the pre-existing .rdata sentinel mapping");
            assert_eq!(
                sentinel_entry.phys_addr(),
                sentinel_phys,
                "loader rollback replaced or freed the pre-existing sentinel frame"
            );
            assert_eq!(
                sentinel_entry.flags()
                    & (PageFlags::PRESENT
                        | PageFlags::USER_ACCESSIBLE
                        | PageFlags::WRITABLE
                        | PageFlags::NO_EXECUTE),
                PageFlags::PRESENT | PageFlags::USER_ACCESSIBLE | PageFlags::NO_EXECUTE,
                "pre-existing sentinel mapping permissions changed"
            );
            assert_eq!(sentinel_ledger.rollback(pe_pml4), Ok(()));
            free_private_pml4(pe_pml4);
        }
        assert_eq!(
            PMM.lock().free_frames(),
            baseline,
            "PMM frame leak detected after real map_4k AlreadyMapped error"
        );
    }

    let _ = writeln!(
        crate::serial::SerialPort,
        "PE8B3_ROLLBACK: injected={} leaked=0 ok",
        cases.len()
    );

    // Success path: load fixture, verify PTE flags & frame bytes, run Ring 3 exit test
    // and negative RO/NX hardware #PF probes, then roll back transactionally.
    let baseline = PMM.lock().free_frames();
    let pe_pml4 = unsafe { alloc_private_pml4(kernel_pml4) };
    let mut ledger = LoadLedger::new();
    let entry_va = unsafe { load_stage8b_image(pe_pml4, &fixture, FaultPoint::None, &mut ledger) }
        .expect("Stage 8b-3 synthetic PE32+ fixture load failed");

    let exit_code: u64;
    let ro_pf_err: u64;
    let nx_pf_err: u64;
    unsafe {
        verify_loaded_ptes_and_bytes(pe_pml4, &fixture);

        map_transactional_user_page(
            pe_pml4,
            PE_STACK_VA,
            PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
            &mut ledger,
        )
        .expect("PE32+ transactional stack setup failed");

        let probe_phys = map_transactional_user_page(
            pe_pml4,
            PE_PROBE_VA,
            PageFlags::USER_ACCESSIBLE,
            &mut ledger,
        )
        .expect("PE32+ RO write probe page setup failed");
        let probe_buf = core::slice::from_raw_parts_mut(probe_phys as *mut u8, 32);
        ring3_test::write_user_write_probe_stub(probe_buf, PE_RDATA_VA);

        write_cr3(pe_pml4);

        // 1. Real Ring 3 execution exiting via SyscallNumber::Exit = 4.
        exit_code = ring3_test::run_ring3_pe_entry(entry_va, PE_STACK_VA + PAGE_SIZE);
        assert_eq!(exit_code, 4, "unexpected Ring 3 PE32+ exit code");

        // 2. Negative Ring 3 write to RO+NX .rdata must #PF with P=1, W/R=1, U/S=1 (0x7).
        let ro_res = ring3_test::run_ring3_read_probe(
            PE_PROBE_VA,
            PE_STACK_VA + PAGE_SIZE,
            PE_RDATA_VA,
            0x7,
            0x7,
        );
        assert!(ro_res.pf_caught, "Ring 3 write to RO .rdata did not fault");
        ro_pf_err = ro_res.pf_err & 0x7;

        // 3. Negative Ring 3 execute fetch on RO+NX .rdata must #PF with P=1, U/S=1, I/D=1 (0x15).
        let nx_rdata = ring3_test::run_ring3_read_probe(
            PE_RDATA_VA,
            PE_STACK_VA + PAGE_SIZE,
            PE_RDATA_VA,
            0x15,
            0x15,
        );
        assert!(nx_rdata.pf_caught, "Ring 3 exec on NX .rdata did not fault");

        // 4. Negative Ring 3 execute fetch on RW+NX .data must #PF with P=1, U/S=1, I/D=1 (0x15).
        let nx_data = ring3_test::run_ring3_read_probe(
            PE_DATA_VA,
            PE_STACK_VA + PAGE_SIZE,
            PE_DATA_VA,
            0x15,
            0x15,
        );
        assert!(nx_data.pf_caught, "Ring 3 exec on NX .data did not fault");
        nx_pf_err = nx_data.pf_err & 0x15;

        write_cr3(kernel_pml4);

        let mut vas_snapshot = [0u64; MAX_IMAGE_PAGES];
        let vas_len = ledger.mapped_count;
        vas_snapshot[..vas_len].copy_from_slice(&ledger.mapped_vas[..vas_len]);
        let mut pts_snapshot = [(0u64, 0usize); MAX_PT_FRAMES];
        let pts_len = ledger.pt_count;
        for (i, slot) in pts_snapshot.iter_mut().enumerate().take(pts_len) {
            *slot = (ledger.pt_frames[i].0, ledger.pt_frames[i].1);
        }

        let rb = ledger.rollback(pe_pml4);
        assert_eq!(rb, Ok(()), "post-exec PE32+ cleanup failed");
        assert_rolled_back_state(pe_pml4, &vas_snapshot[..vas_len], &pts_snapshot[..pts_len]);
        free_private_pml4(pe_pml4);
    }

    assert_eq!(
        PMM.lock().free_frames(),
        baseline,
        "PMM frame leak detected after Stage 8b-3 Ring 3 execution"
    );

    let _ = writeln!(
        crate::serial::SerialPort,
        "PE8B3: fixture_sha256=ok nxe=true ring3_exit={} pte_check=ok bytes_check=ok ro_pf=0x{:x} nx_pf=0x{:x} rollback_cases={} leaked=0 ok",
        exit_code,
        ro_pf_err,
        nx_pf_err,
        cases.len()
    );
}
