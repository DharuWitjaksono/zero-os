#![cfg_attr(not(test), no_std)]

use core::ptr;

pub const PAGE_SIZE: u64 = 4096;
pub const PAGE_MASK: u64 = PAGE_SIZE - 1;
pub const HUGE_PAGE_2M_SIZE: u64 = 2 * 1024 * 1024;
pub const HUGE_PAGE_2M_MASK: u64 = HUGE_PAGE_2M_SIZE - 1;
pub const ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;
pub const ENTRIES_PER_TABLE: usize = 512;

// x86 PAT occupies bit 12 in a 2 MiB PDE but bit 7 in a 4 KiB PTE.
const PAT_LARGE_PAGE: u64 = 1 << 12;
const PAT_4K_PAGE: u64 = 1 << 7;
// Bits 13..20 are reserved in a 2 MiB PDE; bit 12 is the large-page PAT bit.
const HUGE_PAGE_2M_RESERVED_MASK: u64 = 0x1F_E000;

// Permitted leaf flags for 4 KiB PTEs (bits [51:12] belong strictly to the physical frame address).
const ALLOWED_4K_FLAGS: u64 = PageFlags::PRESENT
    | PageFlags::WRITABLE
    | PageFlags::USER_ACCESSIBLE
    | PageFlags::WRITE_THROUGH
    | PageFlags::NO_CACHE
    | PageFlags::ACCESSED
    | PageFlags::DIRTY
    | PAT_4K_PAGE
    | PageFlags::GLOBAL
    | PageFlags::NO_EXECUTE;

// Permitted leaf flags for 2 MiB PDEs (bit 7 is PS, bit 12 is PAT; bits [51:13] must stay clear).
const ALLOWED_2M_FLAGS: u64 = PageFlags::PRESENT
    | PageFlags::WRITABLE
    | PageFlags::USER_ACCESSIBLE
    | PageFlags::WRITE_THROUGH
    | PageFlags::NO_CACHE
    | PageFlags::ACCESSED
    | PageFlags::DIRTY
    | PageFlags::HUGE_PAGE
    | PageFlags::GLOBAL
    | PAT_LARGE_PAGE
    | PageFlags::NO_EXECUTE;

pub struct PageFlags;

impl PageFlags {
    pub const PRESENT: u64 = 1 << 0;
    pub const WRITABLE: u64 = 1 << 1;
    pub const USER_ACCESSIBLE: u64 = 1 << 2;
    pub const WRITE_THROUGH: u64 = 1 << 3;
    pub const NO_CACHE: u64 = 1 << 4;
    pub const ACCESSED: u64 = 1 << 5;
    pub const DIRTY: u64 = 1 << 6;
    pub const HUGE_PAGE: u64 = 1 << 7;
    pub const GLOBAL: u64 = 1 << 8;
    pub const NO_EXECUTE: u64 = 1 << 63;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmmError {
    UnalignedVirtAddr,
    UnalignedPhysAddr,
    InvalidPhysAddr,
    InvalidFlags,
    NonCanonicalVirtAddr,
    PrivilegeEscalation,
    AlreadyMapped,
    NotMapped,
    HugePageEncountered,
    OutOfFrames,
}

#[inline]
pub const fn is_canonical_va(virt: u64) -> bool {
    let sign = (virt >> 47) & 1;
    let upper = virt >> 48;
    if sign == 0 {
        upper == 0
    } else {
        upper == 0xFFFF
    }
}

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageTableEntry(pub u64);

impl PageTableEntry {
    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn new(phys_addr: u64, flags: u64) -> Self {
        Self((phys_addr & ADDR_MASK) | flags)
    }

    #[inline]
    pub const fn is_present(self) -> bool {
        (self.0 & PageFlags::PRESENT) != 0
    }

    #[inline]
    pub const fn is_huge(self) -> bool {
        (self.0 & PageFlags::HUGE_PAGE) != 0
    }

    #[inline]
    pub const fn phys_addr(self) -> u64 {
        self.0 & ADDR_MASK
    }

    #[inline]
    pub const fn flags(self) -> u64 {
        self.0 & !ADDR_MASK
    }

    #[inline]
    pub fn set(&mut self, phys_addr: u64, flags: u64) {
        self.0 = (phys_addr & ADDR_MASK) | flags;
    }

    #[inline]
    pub fn clear(&mut self) {
        self.0 = 0;
    }
}

#[repr(C, align(4096))]
pub struct PageTable {
    pub entries: [PageTableEntry; ENTRIES_PER_TABLE],
}

impl Default for PageTable {
    fn default() -> Self {
        Self::new()
    }
}

impl PageTable {
    pub const fn new() -> Self {
        Self {
            entries: [PageTableEntry::empty(); ENTRIES_PER_TABLE],
        }
    }

    pub fn zero(&mut self) {
        for entry in &mut self.entries {
            entry.clear();
        }
    }
}

#[inline]
pub const fn pml4_index(virt: u64) -> usize {
    ((virt >> 39) & 0x1FF) as usize
}

#[inline]
pub const fn pdpt_index(virt: u64) -> usize {
    ((virt >> 30) & 0x1FF) as usize
}

#[inline]
pub const fn pd_index(virt: u64) -> usize {
    ((virt >> 21) & 0x1FF) as usize
}

#[inline]
pub const fn pt_index(virt: u64) -> usize {
    ((virt >> 12) & 0x1FF) as usize
}

#[inline]
fn validate_phys_aligned(phys: u64) -> Result<(), VmmError> {
    if (phys & PAGE_MASK) != 0 {
        return Err(VmmError::UnalignedPhysAddr);
    }
    if (phys & !ADDR_MASK) != 0 {
        return Err(VmmError::InvalidPhysAddr);
    }
    Ok(())
}

#[inline]
fn validate_4k_flags(flags: u64) -> Result<(), VmmError> {
    if (flags & !ALLOWED_4K_FLAGS) != 0 {
        return Err(VmmError::InvalidFlags);
    }
    Ok(())
}

#[inline]
fn validate_2m_flags(flags: u64) -> Result<(), VmmError> {
    if (flags & !ALLOWED_2M_FLAGS) != 0 {
        return Err(VmmError::InvalidFlags);
    }
    Ok(())
}

#[inline]
fn validate_parent_permissions(parent_flags: u64, leaf_flags: u64) -> Result<(), VmmError> {
    let needs_user = (leaf_flags & PageFlags::USER_ACCESSIBLE) != 0;
    let needs_write = (leaf_flags & PageFlags::WRITABLE) != 0;
    let needs_execute = (leaf_flags & PageFlags::NO_EXECUTE) == 0;

    if (needs_user && (parent_flags & PageFlags::USER_ACCESSIBLE) == 0)
        || (needs_write && (parent_flags & PageFlags::WRITABLE) == 0)
        || (needs_execute && (parent_flags & PageFlags::NO_EXECUTE) != 0)
    {
        return Err(VmmError::PrivilegeEscalation);
    }
    Ok(())
}

/// Map a 4 KiB page into a 4-level x86-64 page table.
///
/// The function invalidates this virtual address on the current processor when built for the
/// kernel target. Callers must still issue a TLB shootdown to every other processor sharing the
/// address space before relying on changed mappings.
///
/// # Safety
/// `pml4_phys` must point to a valid `PageTable` frame, and `phys_to_virt` must
/// return a valid mutable pointer for any physical frame allocated by
/// `alloc_frame` or referenced by a page table entry.
///
/// # Failure behavior
/// This legacy API is not transactional: if an error occurs after intermediate tables have been
/// allocated, those tables remain linked and allocated. Use `map_4k_with_rollback` when the
/// caller intends to recover from mapping errors; otherwise callers must treat such errors as
/// fail-stop and must not continue using the partially modified address space.
pub unsafe fn map_4k<A, T>(
    pml4_phys: u64,
    virt: u64,
    phys: u64,
    flags: u64,
    alloc_frame: &mut A,
    phys_to_virt: &mut T,
) -> Result<(), VmmError>
where
    A: FnMut() -> Option<u64>,
    T: FnMut(u64) -> *mut PageTable,
{
    if !is_canonical_va(virt) {
        return Err(VmmError::NonCanonicalVirtAddr);
    }
    if (virt & PAGE_MASK) != 0 {
        return Err(VmmError::UnalignedVirtAddr);
    }
    validate_phys_aligned(pml4_phys)?;
    validate_phys_aligned(phys)?;
    validate_4k_flags(flags)?;

    let user_flag = flags & PageFlags::USER_ACCESSIBLE;
    let intermediate_flags = PageFlags::PRESENT | PageFlags::WRITABLE | user_flag;

    let indices = [pml4_index(virt), pdpt_index(virt), pd_index(virt)];
    let mut table_phys = pml4_phys;

    for idx in indices {
        let table = &mut *phys_to_virt(table_phys);
        let entry = &mut table.entries[idx];
        if !entry.is_present() {
            let next_phys = alloc_frame().ok_or(VmmError::OutOfFrames)?;
            validate_phys_aligned(next_phys)?;
            let next_ptr = phys_to_virt(next_phys);
            ptr::write_bytes(next_ptr as *mut u8, 0, PAGE_SIZE as usize);
            entry.set(next_phys, intermediate_flags);
            table_phys = next_phys;
        } else {
            if entry.is_huge() {
                return Err(VmmError::HugePageEncountered);
            }
            validate_parent_permissions(entry.flags(), flags)?;
            table_phys = entry.phys_addr();
        }
    }

    let pt = &mut *phys_to_virt(table_phys);
    let leaf = &mut pt.entries[pt_index(virt)];
    if leaf.is_present() {
        return Err(VmmError::AlreadyMapped);
    }
    leaf.set(phys, flags | PageFlags::PRESENT);
    // SAFETY: `map_4k` validated that `virt` is canonical before reaching this point.
    unsafe { flush_tlb_page(virt) };
    Ok(())
}

/// Transactional variant of `map_4k` that rolls back every intermediate page-table
/// frame allocated during this call if any subsequent step fails.
///
/// On error (`OutOfFrames`, `InvalidPhysAddr`, `HugePageEncountered`,
/// `PrivilegeEscalation`, or `AlreadyMapped`), every parent entry written by this call
/// is cleared in reverse order and its newly allocated frame is passed to `free_frame`.
///
/// # Safety
/// Same safety requirements as `map_4k`. In addition, `free_frame` must reclaim
/// physical frames previously returned by `alloc_frame`. The caller must provide exclusive
/// mutation access to this page-table hierarchy and prevent concurrent hardware page walks or
/// mappings through it until this function returns; otherwise rollback could free a table that
/// another CPU has begun using. Callers sharing the address space must also perform the required
/// TLB shootdown before reusing any affected frame.
pub unsafe fn map_4k_with_rollback<A, F, T>(
    pml4_phys: u64,
    virt: u64,
    phys: u64,
    flags: u64,
    alloc_frame: &mut A,
    free_frame: &mut F,
    phys_to_virt: &mut T,
) -> Result<(), VmmError>
where
    A: FnMut() -> Option<u64>,
    F: FnMut(u64),
    T: FnMut(u64) -> *mut PageTable,
{
    if !is_canonical_va(virt) {
        return Err(VmmError::NonCanonicalVirtAddr);
    }
    if (virt & PAGE_MASK) != 0 {
        return Err(VmmError::UnalignedVirtAddr);
    }
    validate_phys_aligned(pml4_phys)?;
    validate_phys_aligned(phys)?;
    validate_4k_flags(flags)?;

    let user_flag = flags & PageFlags::USER_ACCESSIBLE;
    let intermediate_flags = PageFlags::PRESENT | PageFlags::WRITABLE | user_flag;

    let indices = [pml4_index(virt), pdpt_index(virt), pd_index(virt)];
    let mut table_phys = pml4_phys;
    let mut allocated: [(u64, usize, u64, u64); 3] = [(0, 0, 0, 0); 3];
    let mut allocated_len = 0usize;

    let rollback = |allocated: &[(u64, usize, u64, u64)],
                    len: usize,
                    free_frame: &mut F,
                    phys_to_virt: &mut T| {
        for &(parent_phys, idx, child_phys, old_entry) in allocated[..len].iter().rev() {
            let parent = &mut *phys_to_virt(parent_phys);
            // Restore the complete non-present entry, including software-defined bits.
            parent.entries[idx].0 = old_entry;
            free_frame(child_phys);
        }
    };

    for idx in indices {
        let table = &mut *phys_to_virt(table_phys);
        let entry = &mut table.entries[idx];
        if !entry.is_present() {
            let old_entry = entry.0;
            let Some(next_phys) = alloc_frame() else {
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(VmmError::OutOfFrames);
            };
            if let Err(err) = validate_phys_aligned(next_phys) {
                free_frame(next_phys);
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(err);
            }
            let next_ptr = phys_to_virt(next_phys);
            ptr::write_bytes(next_ptr as *mut u8, 0, PAGE_SIZE as usize);
            entry.set(next_phys, intermediate_flags);
            allocated[allocated_len] = (table_phys, idx, next_phys, old_entry);
            allocated_len += 1;
            table_phys = next_phys;
        } else {
            if entry.is_huge() {
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(VmmError::HugePageEncountered);
            }
            if let Err(err) = validate_parent_permissions(entry.flags(), flags) {
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(err);
            }
            table_phys = entry.phys_addr();
        }
    }

    let pt = &mut *phys_to_virt(table_phys);
    let leaf = &mut pt.entries[pt_index(virt)];
    if leaf.is_present() {
        rollback(&allocated, allocated_len, free_frame, phys_to_virt);
        return Err(VmmError::AlreadyMapped);
    }
    leaf.set(phys, flags | PageFlags::PRESENT);
    // SAFETY: `map_4k_with_rollback` validated that `virt` is canonical above.
    unsafe { flush_tlb_page(virt) };
    Ok(())
}

/// Map a 2 MiB huge page into a 4-level x86-64 page table.
///
/// The function invalidates this virtual address on the current processor when built for the
/// kernel target. Callers must still issue a TLB shootdown to every other processor sharing the
/// address space before relying on changed mappings.
///
/// # Contract
/// - `requires`: `virt` and `phys` are 2 MiB-aligned (`& 0x1F_FFFF == 0`), `pml4_phys` is 4 KiB-aligned.
/// - `ensures`: the PD entry for `virt` maps to `phys` with `PRESENT | HUGE_PAGE | flags`.
///
/// # Safety
/// `pml4_phys` must point to a valid `PageTable` frame, and `phys_to_virt` must
/// return a valid mutable pointer for every table accessed.
///
/// # Failure behavior
/// This legacy API is not transactional: if an error occurs after intermediate tables have been
/// allocated, those tables remain linked and allocated. Use `map_2m_with_rollback` when the
/// caller intends to recover from mapping errors; otherwise callers must treat such errors as
/// fail-stop and must not continue using the partially modified address space.
pub unsafe fn map_2m<A, T>(
    pml4_phys: u64,
    virt: u64,
    phys: u64,
    flags: u64,
    alloc_frame: &mut A,
    phys_to_virt: &mut T,
) -> Result<(), VmmError>
where
    A: FnMut() -> Option<u64>,
    T: FnMut(u64) -> *mut PageTable,
{
    if !is_canonical_va(virt) {
        return Err(VmmError::NonCanonicalVirtAddr);
    }
    if (virt & HUGE_PAGE_2M_MASK) != 0 {
        return Err(VmmError::UnalignedVirtAddr);
    }
    if (phys & HUGE_PAGE_2M_MASK) != 0 {
        return Err(VmmError::UnalignedPhysAddr);
    }
    validate_phys_aligned(pml4_phys)?;
    validate_phys_aligned(phys)?;
    validate_2m_flags(flags)?;

    let user_flag = flags & PageFlags::USER_ACCESSIBLE;
    let intermediate_flags = PageFlags::PRESENT | PageFlags::WRITABLE | user_flag;

    let indices = [pml4_index(virt), pdpt_index(virt)];
    let mut table_phys = pml4_phys;

    for idx in indices {
        let table = &mut *phys_to_virt(table_phys);
        let entry = &mut table.entries[idx];
        if !entry.is_present() {
            let next_phys = alloc_frame().ok_or(VmmError::OutOfFrames)?;
            validate_phys_aligned(next_phys)?;
            let next_ptr = phys_to_virt(next_phys);
            ptr::write_bytes(next_ptr as *mut u8, 0, PAGE_SIZE as usize);
            entry.set(next_phys, intermediate_flags);
            table_phys = next_phys;
        } else {
            if entry.is_huge() {
                return Err(VmmError::HugePageEncountered);
            }
            validate_parent_permissions(entry.flags(), flags)?;
            table_phys = entry.phys_addr();
        }
    }

    let pd = &mut *phys_to_virt(table_phys);
    let leaf = &mut pd.entries[pd_index(virt)];
    if leaf.is_present() {
        return Err(VmmError::AlreadyMapped);
    }
    leaf.set(phys, flags | PageFlags::PRESENT | PageFlags::HUGE_PAGE);
    // SAFETY: `map_2m` validated that `virt` is canonical before reaching this point.
    unsafe { flush_tlb_page(virt) };
    Ok(())
}

/// Transactional variant of `map_2m` that rolls back every intermediate page-table
/// frame allocated during this call if any subsequent step fails.
///
/// # Safety
/// Same safety requirements as `map_2m`. In addition, `free_frame` must reclaim
/// physical frames previously returned by `alloc_frame`. The caller must provide exclusive
/// mutation access to this page-table hierarchy and prevent concurrent hardware page walks or
/// mappings through it until this function returns; otherwise rollback could free a table that
/// another CPU has begun using. Callers sharing the address space must also perform the required
/// TLB shootdown before reusing any affected frame.
pub unsafe fn map_2m_with_rollback<A, F, T>(
    pml4_phys: u64,
    virt: u64,
    phys: u64,
    flags: u64,
    alloc_frame: &mut A,
    free_frame: &mut F,
    phys_to_virt: &mut T,
) -> Result<(), VmmError>
where
    A: FnMut() -> Option<u64>,
    F: FnMut(u64),
    T: FnMut(u64) -> *mut PageTable,
{
    if !is_canonical_va(virt) {
        return Err(VmmError::NonCanonicalVirtAddr);
    }
    if (virt & HUGE_PAGE_2M_MASK) != 0 {
        return Err(VmmError::UnalignedVirtAddr);
    }
    if (phys & HUGE_PAGE_2M_MASK) != 0 {
        return Err(VmmError::UnalignedPhysAddr);
    }
    validate_phys_aligned(pml4_phys)?;
    validate_phys_aligned(phys)?;
    validate_2m_flags(flags)?;

    let user_flag = flags & PageFlags::USER_ACCESSIBLE;
    let intermediate_flags = PageFlags::PRESENT | PageFlags::WRITABLE | user_flag;

    let indices = [pml4_index(virt), pdpt_index(virt)];
    let mut table_phys = pml4_phys;
    let mut allocated: [(u64, usize, u64, u64); 2] = [(0, 0, 0, 0); 2];
    let mut allocated_len = 0usize;

    let rollback = |allocated: &[(u64, usize, u64, u64)],
                    len: usize,
                    free_frame: &mut F,
                    phys_to_virt: &mut T| {
        for &(parent_phys, idx, child_phys, old_entry) in allocated[..len].iter().rev() {
            let parent = &mut *phys_to_virt(parent_phys);
            // Restore the complete non-present entry, including software-defined bits.
            parent.entries[idx].0 = old_entry;
            free_frame(child_phys);
        }
    };

    for idx in indices {
        let table = &mut *phys_to_virt(table_phys);
        let entry = &mut table.entries[idx];
        if !entry.is_present() {
            let old_entry = entry.0;
            let Some(next_phys) = alloc_frame() else {
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(VmmError::OutOfFrames);
            };
            if let Err(err) = validate_phys_aligned(next_phys) {
                free_frame(next_phys);
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(err);
            }
            let next_ptr = phys_to_virt(next_phys);
            ptr::write_bytes(next_ptr as *mut u8, 0, PAGE_SIZE as usize);
            entry.set(next_phys, intermediate_flags);
            allocated[allocated_len] = (table_phys, idx, next_phys, old_entry);
            allocated_len += 1;
            table_phys = next_phys;
        } else {
            if entry.is_huge() {
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(VmmError::HugePageEncountered);
            }
            if let Err(err) = validate_parent_permissions(entry.flags(), flags) {
                rollback(&allocated, allocated_len, free_frame, phys_to_virt);
                return Err(err);
            }
            table_phys = entry.phys_addr();
        }
    }

    let pd = &mut *phys_to_virt(table_phys);
    let leaf = &mut pd.entries[pd_index(virt)];
    if leaf.is_present() {
        rollback(&allocated, allocated_len, free_frame, phys_to_virt);
        return Err(VmmError::AlreadyMapped);
    }
    leaf.set(phys, flags | PageFlags::PRESENT | PageFlags::HUGE_PAGE);
    // SAFETY: `map_2m_with_rollback` validated that `virt` is canonical above.
    unsafe { flush_tlb_page(virt) };
    Ok(())
}

/// Mark one existing 4 KiB mapping as uncached for MMIO.
///
/// Existing 2 MiB mappings are split into 4 KiB leaves as needed. The caller must apply the
/// same memory type to every virtual alias of this physical range and shoot down remote CPUs.
/// `PWT | PCD` selects PAT entry 3, which the kernel initializes to UC on each processor.
///
/// # Safety
/// `pml4_phys` and `phys_to_virt` must reference valid page tables, and `alloc_frame` must return
/// a valid, writable, zeroable page-table frame. The free callback must release frames returned
/// by the allocator and is called if the allocator violates the alignment/address contract.
pub unsafe fn mark_mmio_page_uncached<A, F, T>(
    pml4_phys: u64,
    virt: u64,
    alloc_frame: &mut A,
    free_frame: &mut F,
    phys_to_virt: &mut T,
) -> Result<(), VmmError>
where
    A: FnMut() -> Option<u64>,
    F: FnMut(u64),
    T: FnMut(u64) -> *mut PageTable,
{
    if !is_canonical_va(virt) {
        return Err(VmmError::NonCanonicalVirtAddr);
    }
    if (virt & PAGE_MASK) != 0 {
        return Err(VmmError::UnalignedVirtAddr);
    }
    validate_phys_aligned(pml4_phys)?;

    let pml4 = &*phys_to_virt(pml4_phys);
    let pml4e = pml4.entries[pml4_index(virt)];
    if !pml4e.is_present() {
        return Err(VmmError::NotMapped);
    }
    if pml4e.is_huge() {
        return Err(VmmError::HugePageEncountered);
    }

    let pdpt = &*phys_to_virt(pml4e.phys_addr());
    let pdpte = pdpt.entries[pdpt_index(virt)];
    if !pdpte.is_present() {
        return Err(VmmError::NotMapped);
    }
    if pdpte.is_huge() {
        return Err(VmmError::HugePageEncountered);
    }

    let pd = &mut *phys_to_virt(pdpte.phys_addr());
    let pde = &mut pd.entries[pd_index(virt)];
    if !pde.is_present() {
        return Err(VmmError::NotMapped);
    }
    if pde.is_huge() {
        let huge_entry = *pde;
        if huge_entry.0 & HUGE_PAGE_2M_RESERVED_MASK != 0 {
            return Err(VmmError::InvalidPhysAddr);
        }
        let pt_phys = alloc_frame().ok_or(VmmError::OutOfFrames)?;
        if let Err(err) = validate_phys_aligned(pt_phys) {
            free_frame(pt_phys);
            return Err(err);
        }
        let pt = phys_to_virt(pt_phys);
        ptr::write_bytes(pt as *mut u8, 0, PAGE_SIZE as usize);
        let base_phys = huge_entry.phys_addr() & !HUGE_PAGE_2M_MASK;
        let mut leaf_flags = huge_entry.flags() & !PageFlags::HUGE_PAGE;
        // The large-page PAT bit is outside ADDR_MASK and must be translated to the
        // 4 KiB PTE PAT position; otherwise splitting silently changes cache type.
        if (huge_entry.0 & PAT_LARGE_PAGE) != 0 {
            leaf_flags |= PAT_4K_PAGE;
        }
        let pt_ref = &mut *pt;
        for (idx, entry) in pt_ref
            .entries
            .iter_mut()
            .enumerate()
            .take(ENTRIES_PER_TABLE)
        {
            entry.set(
                base_phys + (idx as u64) * PAGE_SIZE,
                leaf_flags | PageFlags::PRESENT,
            );
        }
        let parent_flags = PageFlags::PRESENT
            | PageFlags::WRITABLE
            | (huge_entry.flags() & PageFlags::USER_ACCESSIBLE);
        pde.set(pt_phys, parent_flags);
    }

    let pt = &mut *phys_to_virt(pde.phys_addr());
    let leaf = &mut pt.entries[pt_index(virt)];
    if !leaf.is_present() {
        return Err(VmmError::NotMapped);
    }
    leaf.set(
        leaf.phys_addr(),
        (leaf.flags() & !PAT_4K_PAGE) | PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE,
    );
    // SAFETY: `virt` was checked for canonicality above.
    unsafe { flush_tlb_page(virt) };
    Ok(())
}

#[derive(Clone, Copy)]
struct MmioPdeLocation {
    pd_phys: u64,
    index: usize,
    entry: PageTableEntry,
    mapped_phys: u64,
}

/// Mark the same physical 4 KiB page uncached through both kernel aliases as one transaction.
///
/// Any huge-page splits for either alias are fully allocated and prepared before either parent
/// entry is published. If the second split cannot be prepared, the first frame is returned and
/// neither alias is changed. This prevents one alias becoming UC while the other remains WB.
///
/// # Safety
/// `pml4_phys`, `phys_to_virt`, and allocator callbacks must satisfy the same requirements as
/// `mark_mmio_page_uncached`. In addition, the caller must prevent every CPU and device-facing
/// software path from accessing either alias until both aliases have been updated and the
/// required local/remote TLB invalidations have completed. The page-table hierarchy must not be
/// concurrently modified while this operation runs. The caller must also ensure the two aliases
/// refer to the same physical MMIO page and use a compatible memory-type policy for all aliases.
pub unsafe fn mark_mmio_page_pair_uncached<A, F, T>(
    pml4_phys: u64,
    virt_a: u64,
    virt_b: u64,
    alloc_frame: &mut A,
    free_frame: &mut F,
    phys_to_virt: &mut T,
) -> Result<(), VmmError>
where
    A: FnMut() -> Option<u64>,
    F: FnMut(u64),
    T: FnMut(u64) -> *mut PageTable,
{
    let locate = |virt: u64, phys_to_virt: &mut T| -> Result<MmioPdeLocation, VmmError> {
        if !is_canonical_va(virt) {
            return Err(VmmError::NonCanonicalVirtAddr);
        }
        if (virt & PAGE_MASK) != 0 {
            return Err(VmmError::UnalignedVirtAddr);
        }

        let pml4 = &*phys_to_virt(pml4_phys);
        let pml4e = pml4.entries[pml4_index(virt)];
        if !pml4e.is_present() {
            return Err(VmmError::NotMapped);
        }
        if pml4e.is_huge() {
            return Err(VmmError::HugePageEncountered);
        }

        let pdpt = &*phys_to_virt(pml4e.phys_addr());
        let pdpte = pdpt.entries[pdpt_index(virt)];
        if !pdpte.is_present() {
            return Err(VmmError::NotMapped);
        }
        if pdpte.is_huge() {
            return Err(VmmError::HugePageEncountered);
        }

        let pd_phys = pdpte.phys_addr();
        let pd = &*phys_to_virt(pd_phys);
        let pde_index = pd_index(virt);
        let pde = pd.entries[pde_index];
        if !pde.is_present() {
            return Err(VmmError::NotMapped);
        }

        let mapped_phys = if pde.is_huge() {
            if pde.0 & HUGE_PAGE_2M_RESERVED_MASK != 0 {
                return Err(VmmError::InvalidPhysAddr);
            }
            (pde.phys_addr() & !HUGE_PAGE_2M_MASK) | (virt & HUGE_PAGE_2M_MASK)
        } else {
            let pt = &*phys_to_virt(pde.phys_addr());
            let pte = pt.entries[pt_index(virt)];
            if !pte.is_present() {
                return Err(VmmError::NotMapped);
            }
            pte.phys_addr()
        };

        Ok(MmioPdeLocation {
            pd_phys,
            index: pde_index,
            entry: pde,
            mapped_phys,
        })
    };

    validate_phys_aligned(pml4_phys)?;
    let a = locate(virt_a, phys_to_virt)?;
    let b = locate(virt_b, phys_to_virt)?;
    if a.mapped_phys != b.mapped_phys {
        return Err(VmmError::InvalidPhysAddr);
    }
    if virt_a == virt_b {
        return Err(VmmError::InvalidPhysAddr);
    }

    let prepare_split = |location: MmioPdeLocation,
                         alloc_frame: &mut A,
                         free_frame: &mut F,
                         phys_to_virt: &mut T|
     -> Result<Option<u64>, VmmError> {
        if !location.entry.is_huge() {
            return Ok(None);
        }

        let pt_phys = alloc_frame().ok_or(VmmError::OutOfFrames)?;
        if let Err(err) = validate_phys_aligned(pt_phys) {
            free_frame(pt_phys);
            return Err(err);
        }

        let pt = phys_to_virt(pt_phys);
        ptr::write_bytes(pt as *mut u8, 0, PAGE_SIZE as usize);
        let base_phys = location.entry.phys_addr() & !HUGE_PAGE_2M_MASK;
        let mut leaf_flags = location.entry.flags() & !PageFlags::HUGE_PAGE;
        if (location.entry.0 & PAT_LARGE_PAGE) != 0 {
            leaf_flags |= PAT_4K_PAGE;
        }
        let pt_ref = &mut *pt;
        for (idx, entry) in pt_ref.entries.iter_mut().enumerate() {
            entry.set(
                base_phys + (idx as u64) * PAGE_SIZE,
                leaf_flags | PageFlags::PRESENT,
            );
        }
        Ok(Some(pt_phys))
    };

    let split_a = prepare_split(a, alloc_frame, free_frame, phys_to_virt)?;
    let split_b = match prepare_split(b, alloc_frame, free_frame, phys_to_virt) {
        Ok(split) => split,
        Err(err) => {
            if let Some(pt_phys) = split_a {
                free_frame(pt_phys);
            }
            return Err(err);
        }
    };

    let publish_split = |location: MmioPdeLocation, pt_phys: Option<u64>, phys_to_virt: &mut T| {
        if let Some(pt_phys) = pt_phys {
            let parent = &mut *phys_to_virt(location.pd_phys);
            let parent_flags = PageFlags::PRESENT
                | PageFlags::WRITABLE
                | (location.entry.flags() & PageFlags::USER_ACCESSIBLE);
            parent.entries[location.index].set(pt_phys, parent_flags);
        }
    };
    publish_split(a, split_a, phys_to_virt);
    publish_split(b, split_b, phys_to_virt);

    let mark_leaf =
        |location: MmioPdeLocation, split: Option<u64>, virt: u64, phys_to_virt: &mut T| {
            let pt_phys = split.unwrap_or_else(|| location.entry.phys_addr());
            let pt = &mut *phys_to_virt(pt_phys);
            let leaf = &mut pt.entries[pt_index(virt)];
            // Both the original PTE and every generated PTE were checked/present before publication.
            leaf.set(
                leaf.phys_addr(),
                (leaf.flags() & !PAT_4K_PAGE) | PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE,
            );
        };
    mark_leaf(a, split_a, virt_a, phys_to_virt);
    mark_leaf(b, split_b, virt_b, phys_to_virt);

    // SAFETY: Both addresses were checked for canonicality above.
    unsafe {
        flush_tlb_page(virt_a);
        flush_tlb_page(virt_b);
    }
    Ok(())
}

/// Invalidate one address from the local processor's TLB.
///
/// This deliberately does not send an IPI or invalidate another processor's TLB.
///
/// # Safety
/// `virt` must be a canonical virtual address.
#[inline]
pub unsafe fn flush_tlb_page(virt: u64) {
    #[cfg(all(target_arch = "x86_64", target_os = "none"))]
    // SAFETY: The caller guarantees a canonical address and this operation affects only local TLB state.
    core::arch::asm!("invlpg [{}]", in(reg) virt, options(nostack, preserves_flags));
    #[cfg(not(all(target_arch = "x86_64", target_os = "none")))]
    let _ = virt;
}

/// Clone kernel-owned PML4 entries into a new zeroed PML4 frame for per-process `CR3` isolation.
/// Copies `PML4[0]` (identity-mapped kernel/MMIO bootstrap window) and `PML4[256..512]`
/// (higher-half kernel space) while leaving user-space slots `PML4[1..256]` empty.
///
/// # Safety
/// `src_pml4_phys` must be a valid page-aligned PML4 table and `dst_pml4_phys` must be a
/// distinct, writable, page-aligned 4 KiB frame accessible through `phys_to_virt`.
pub unsafe fn clone_kernel_pml4<T>(
    src_pml4_phys: u64,
    dst_pml4_phys: u64,
    phys_to_virt: &mut T,
) -> Result<(), VmmError>
where
    T: FnMut(u64) -> *mut PageTable,
{
    validate_phys_aligned(src_pml4_phys)?;
    validate_phys_aligned(dst_pml4_phys)?;
    if src_pml4_phys == dst_pml4_phys {
        return Err(VmmError::InvalidPhysAddr);
    }
    let src = &*phys_to_virt(src_pml4_phys);
    let dst = &mut *phys_to_virt(dst_pml4_phys);
    dst.entries = [PageTableEntry::empty(); 512];
    dst.entries[0] = src.entries[0];
    dst.entries[256..512].copy_from_slice(&src.entries[256..512]);
    Ok(())
}

/// Return the leaf `PageTableEntry` for `virt` so callers can inspect permission bits.
///
/// # Safety
/// `pml4_phys` and `phys_to_virt` must remain valid while walking the page table.
pub unsafe fn translate_entry<T>(
    pml4_phys: u64,
    virt: u64,
    phys_to_virt: &mut T,
) -> Option<PageTableEntry>
where
    T: FnMut(u64) -> *mut PageTable,
{
    let pml4 = &*phys_to_virt(pml4_phys);
    let pml4e = pml4.entries[pml4_index(virt)];
    if !pml4e.is_present() {
        return None;
    }

    let pdpt = &*phys_to_virt(pml4e.phys_addr());
    let pdpte = pdpt.entries[pdpt_index(virt)];
    if !pdpte.is_present() {
        return None;
    }
    if pdpte.is_huge() {
        return Some(pdpte);
    }

    let pd = &*phys_to_virt(pdpte.phys_addr());
    let pde = pd.entries[pd_index(virt)];
    if !pde.is_present() {
        return None;
    }
    if pde.is_huge() {
        return Some(pde);
    }

    let pt = &*phys_to_virt(pde.phys_addr());
    let pte = pt.entries[pt_index(virt)];
    if !pte.is_present() {
        return None;
    }
    Some(pte)
}

/// Translate a virtual address to its physical address (supports 4 KiB, 2 MiB, and 1 GiB pages).
///
/// # Safety
/// `pml4_phys` and `phys_to_virt` must remain valid while walking the page table.
pub unsafe fn translate<T>(pml4_phys: u64, virt: u64, phys_to_virt: &mut T) -> Option<u64>
where
    T: FnMut(u64) -> *mut PageTable,
{
    let pml4 = &*phys_to_virt(pml4_phys);
    let pml4e = pml4.entries[pml4_index(virt)];
    if !pml4e.is_present() {
        return None;
    }

    let pdpt = &*phys_to_virt(pml4e.phys_addr());
    let pdpte = pdpt.entries[pdpt_index(virt)];
    if !pdpte.is_present() {
        return None;
    }
    if pdpte.is_huge() {
        let base = pdpte.phys_addr() & !0x3FFF_FFFF;
        return Some(base | (virt & 0x3FFF_FFFF));
    }

    let pd = &*phys_to_virt(pdpte.phys_addr());
    let pde = pd.entries[pd_index(virt)];
    if !pde.is_present() {
        return None;
    }
    if pde.is_huge() {
        let base = pde.phys_addr() & !0x1F_FFFF;
        return Some(base | (virt & 0x1F_FFFF));
    }

    let pt = &*phys_to_virt(pde.phys_addr());
    let pte = pt.entries[pt_index(virt)];
    if !pte.is_present() {
        return None;
    }
    Some(pte.phys_addr() | (virt & PAGE_MASK))
}

/// Unmap a 4 KiB page and return the previously mapped physical address.
///
/// The function invalidates this virtual address on the current processor when built for the
/// kernel target. Callers must still issue a TLB shootdown to every other processor sharing the
/// address space before releasing or reusing the unmapped physical frame.
///
/// # Safety
/// `pml4_phys` and `phys_to_virt` must remain valid while modifying the page table.
pub unsafe fn unmap_4k<T>(pml4_phys: u64, virt: u64, phys_to_virt: &mut T) -> Result<u64, VmmError>
where
    T: FnMut(u64) -> *mut PageTable,
{
    if (virt & PAGE_MASK) != 0 {
        return Err(VmmError::UnalignedVirtAddr);
    }
    if !is_canonical_va(virt) {
        return Err(VmmError::NonCanonicalVirtAddr);
    }
    validate_phys_aligned(pml4_phys)?;

    let pml4 = &*phys_to_virt(pml4_phys);
    let pml4e = pml4.entries[pml4_index(virt)];
    if !pml4e.is_present() {
        return Err(VmmError::NotMapped);
    }

    let pdpt = &*phys_to_virt(pml4e.phys_addr());
    let pdpte = pdpt.entries[pdpt_index(virt)];
    if !pdpte.is_present() {
        return Err(VmmError::NotMapped);
    }
    if pdpte.is_huge() {
        return Err(VmmError::HugePageEncountered);
    }

    let pd = &*phys_to_virt(pdpte.phys_addr());
    let pde = pd.entries[pd_index(virt)];
    if !pde.is_present() {
        return Err(VmmError::NotMapped);
    }
    if pde.is_huge() {
        return Err(VmmError::HugePageEncountered);
    }

    let pt = &mut *phys_to_virt(pde.phys_addr());
    let leaf = &mut pt.entries[pt_index(virt)];
    if !leaf.is_present() {
        return Err(VmmError::NotMapped);
    }
    let old_phys = leaf.phys_addr();
    leaf.clear();
    // SAFETY: `unmap_4k` validated that `virt` is canonical before reaching this point.
    unsafe { flush_tlb_page(virt) };
    Ok(old_phys)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockArena {
        tables: Vec<Box<PageTable>>,
    }

    impl MockArena {
        fn new(count: usize) -> Self {
            let mut tables = Vec::with_capacity(count);
            for _ in 0..count {
                tables.push(Box::new(PageTable::new()));
            }
            Self { tables }
        }

        fn ptr_of(&mut self, phys: u64) -> *mut PageTable {
            let idx = (phys / PAGE_SIZE) as usize;
            &mut *self.tables[idx] as *mut PageTable
        }
    }

    #[test]
    fn map_translate_and_unmap_higher_half() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let pml4_phys = 0u64;
        let virt = 0xFFFF_8000_0020_0000u64;
        let phys = 0x0020_0000u64;

        let mut alloc = || {
            if next >= 8 {
                return None;
            }
            let addr = next * PAGE_SIZE;
            next += 1;
            Some(addr)
        };
        let mut p2v = |p: u64| arena.ptr_of(p);

        unsafe {
            assert_eq!(translate(pml4_phys, virt, &mut p2v), None);
            map_4k(
                pml4_phys,
                virt,
                phys,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            assert_eq!(
                translate(pml4_phys, virt + 0x123, &mut p2v),
                Some(phys + 0x123)
            );
            assert_eq!(
                map_4k(
                    pml4_phys,
                    virt,
                    phys,
                    PageFlags::WRITABLE,
                    &mut alloc,
                    &mut p2v
                ),
                Err(VmmError::AlreadyMapped)
            );
            assert_eq!(unmap_4k(pml4_phys, virt, &mut p2v), Ok(phys));
            assert_eq!(translate(pml4_phys, virt, &mut p2v), None);
            assert_eq!(
                unmap_4k(pml4_phys, virt, &mut p2v),
                Err(VmmError::NotMapped)
            );
        }
    }

    #[test]
    fn rejects_unaligned_addresses() {
        let mut arena = MockArena::new(2);
        let mut alloc = || None;
        let mut p2v = |p: u64| arena.ptr_of(p);
        unsafe {
            assert_eq!(
                map_4k(0, 0x1001, 0x2000, PageFlags::WRITABLE, &mut alloc, &mut p2v),
                Err(VmmError::UnalignedVirtAddr)
            );
            assert_eq!(
                map_4k(0, 0x1000, 0x2001, PageFlags::WRITABLE, &mut alloc, &mut p2v),
                Err(VmmError::UnalignedPhysAddr)
            );
        }
    }

    #[test]
    fn map_2m_and_translate_huge_page() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let pml4_phys = 0u64;
        let virt = 0xFFFF_8000_0020_0000u64;
        let phys = 0x0020_0000u64;

        let mut alloc = || {
            if next >= 8 {
                return None;
            }
            let addr = next * PAGE_SIZE;
            next += 1;
            Some(addr)
        };
        let mut p2v = |p: u64| arena.ptr_of(p);

        unsafe {
            map_2m(
                pml4_phys,
                virt,
                phys,
                PageFlags::WRITABLE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            assert_eq!(
                translate(pml4_phys, virt + 0x1234, &mut p2v),
                Some(phys + 0x1234)
            );
            assert_eq!(
                map_2m(
                    pml4_phys,
                    virt + 0x1000,
                    phys,
                    PageFlags::WRITABLE,
                    &mut alloc,
                    &mut p2v
                ),
                Err(VmmError::UnalignedVirtAddr)
            );
            assert_eq!(
                map_2m(
                    pml4_phys,
                    virt,
                    phys,
                    PageFlags::WRITABLE,
                    &mut alloc,
                    &mut p2v
                ),
                Err(VmmError::AlreadyMapped)
            );
        }
    }

    #[test]
    fn marking_mmio_rejects_reserved_ps_bit_in_pml4_entry() {
        let mut arena = MockArena::new(4);
        let mut p2v = |phys: u64| arena.ptr_of(phys);
        let mut allocation_calls = 0usize;
        let mut alloc = || {
            allocation_calls += 1;
            Some(2 * PAGE_SIZE)
        };
        let mut free = |_frame: u64| {};
        let virt = 0x4000u64;

        unsafe {
            (&mut *p2v(0)).entries[pml4_index(virt)]
                .set(PAGE_SIZE, PageFlags::PRESENT | PageFlags::HUGE_PAGE);
            assert_eq!(
                mark_mmio_page_uncached(0, virt, &mut alloc, &mut free, &mut p2v),
                Err(VmmError::HugePageEncountered)
            );
        }
        assert_eq!(allocation_calls, 0);
    }

    #[test]
    fn marking_mmio_rejects_absent_4k_leaf_without_mutating_it() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let mut alloc = || {
            let frame = next * PAGE_SIZE;
            next += 1;
            Some(frame)
        };
        let mut p2v = |phys: u64| arena.ptr_of(phys);
        let virt = 0x4000u64;

        unsafe {
            map_4k(
                0,
                virt + 2 * PAGE_SIZE,
                8 * PAGE_SIZE,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();

            let mut allocation_calls = 0usize;
            let mut alloc_none = || {
                allocation_calls += 1;
                None
            };
            let mut free = |_frame: u64| {};
            assert_eq!(
                mark_mmio_page_uncached(0, virt + PAGE_SIZE, &mut alloc_none, &mut free, &mut p2v),
                Err(VmmError::NotMapped)
            );
            assert_eq!(allocation_calls, 0);
            let leaf = translate_entry(0, virt + PAGE_SIZE, &mut p2v);
            assert_eq!(leaf, None);
        }
    }

    #[test]
    fn marking_mmio_rejects_reserved_bits_in_large_page_pde() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let mut alloc = || {
            let frame = next * PAGE_SIZE;
            next += 1;
            Some(frame)
        };
        let mut p2v = |phys: u64| arena.ptr_of(phys);
        let virt = 0x0020_0000u64;

        unsafe {
            map_2m(
                0,
                virt,
                0x0040_0000,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();

            let pml4e = (&*p2v(0)).entries[pml4_index(virt)];
            let pdpte = (&*p2v(pml4e.phys_addr())).entries[pdpt_index(virt)];
            let pd = &mut *p2v(pdpte.phys_addr());
            let pde = &mut pd.entries[pd_index(virt)];
            pde.0 |= 1 << 13; // Reserved for 2 MiB PDEs; bit 12 alone is PAT.
            let malformed_entry = pde.0;

            let mut allocation_calls = 0usize;
            let mut alloc_after_corruption = || {
                allocation_calls += 1;
                Some(7 * PAGE_SIZE)
            };
            let mut free = |_frame: u64| {};
            assert_eq!(
                mark_mmio_page_uncached(
                    0,
                    virt + PAGE_SIZE,
                    &mut alloc_after_corruption,
                    &mut free,
                    &mut p2v,
                ),
                Err(VmmError::InvalidPhysAddr)
            );
            assert_eq!(allocation_calls, 0);
            let pml4e = (&*p2v(0)).entries[pml4_index(virt)];
            let pdpte = (&*p2v(pml4e.phys_addr())).entries[pdpt_index(virt)];
            let pd = &*p2v(pdpte.phys_addr());
            assert_eq!(pd.entries[pd_index(virt)].0, malformed_entry);
        }
    }

    #[test]
    fn marking_mmio_releases_invalid_split_frame_without_mutating_mapping() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let mut alloc = || {
            let addr = next * PAGE_SIZE;
            next += 1;
            Some(addr)
        };
        let mut p2v = |p: u64| arena.ptr_of(p);
        let virt = 0x0020_0000u64;
        let phys = 0x0040_0000u64;

        unsafe {
            map_2m(
                0,
                virt,
                phys,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
        }

        for (bad_frame, expected) in [
            (0x3001u64, VmmError::UnalignedPhysAddr),
            (ADDR_MASK + PAGE_SIZE, VmmError::InvalidPhysAddr),
        ] {
            let mut next_bad = Some(bad_frame);
            let mut alloc_bad = || next_bad.take();
            let mut freed = None;
            let mut free = |frame| freed = Some(frame);

            assert_eq!(
                unsafe {
                    mark_mmio_page_uncached(
                        0,
                        virt + PAGE_SIZE,
                        &mut alloc_bad,
                        &mut free,
                        &mut p2v,
                    )
                },
                Err(expected)
            );
            assert_eq!(freed, Some(bad_frame));
            assert_eq!(
                unsafe { translate(0, virt + PAGE_SIZE, &mut p2v) },
                Some(phys + PAGE_SIZE),
                "failed split must leave the original huge mapping intact"
            );
        }
    }

    #[test]
    fn marking_mmio_alias_pair_is_transactional_and_preserves_pat_neighbors() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let mut alloc = || {
            if next >= 8 {
                return None;
            }
            let frame = next * PAGE_SIZE;
            next += 1;
            Some(frame)
        };
        let mut p2v = |phys: u64| arena.ptr_of(phys);
        let virt_a = 0x0020_0000u64;
        let virt_b = 0xFFFF_8000_0020_0000u64;
        let phys = 0x0040_0000u64;

        unsafe {
            map_2m(
                0,
                virt_a,
                phys,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE | PAT_LARGE_PAGE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            map_2m(
                0,
                virt_b,
                phys,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE | PAT_LARGE_PAGE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();

            let mut free = |_frame: u64| {};
            mark_mmio_page_pair_uncached(
                0,
                virt_a + PAGE_SIZE,
                virt_b + PAGE_SIZE,
                &mut alloc,
                &mut free,
                &mut p2v,
            )
            .unwrap();

            for virt in [virt_a + PAGE_SIZE, virt_b + PAGE_SIZE] {
                let leaf = translate_entry(0, virt, &mut p2v).unwrap();
                assert_eq!(leaf.phys_addr(), phys + PAGE_SIZE);
                assert_eq!(
                    leaf.flags() & (PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE),
                    PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE
                );
                assert_eq!(leaf.flags() & PAT_4K_PAGE, 0);
            }
            for virt in [virt_a + 2 * PAGE_SIZE, virt_b + 2 * PAGE_SIZE] {
                let neighbor = translate_entry(0, virt, &mut p2v).unwrap();
                assert_ne!(neighbor.flags() & PAT_4K_PAGE, 0);
            }
        }
    }

    #[test]
    fn marking_mmio_alias_pair_supports_two_leaves_in_the_same_page_table() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let mut alloc = || {
            if next >= 8 {
                return None;
            }
            let frame = next * PAGE_SIZE;
            next += 1;
            Some(frame)
        };
        let mut p2v = |phys: u64| arena.ptr_of(phys);
        let virt_a = 0x0020_0000u64;
        let virt_b = virt_a + PAGE_SIZE;
        let phys = 0x0040_0000u64;

        unsafe {
            map_4k(0, virt_a, phys, PageFlags::WRITABLE, &mut alloc, &mut p2v).unwrap();
            map_4k(0, virt_b, phys, PageFlags::WRITABLE, &mut alloc, &mut p2v).unwrap();
            let mut free = |_frame: u64| {};
            mark_mmio_page_pair_uncached(0, virt_a, virt_b, &mut alloc, &mut free, &mut p2v)
                .unwrap();

            for virt in [virt_a, virt_b] {
                let leaf = translate_entry(0, virt, &mut p2v).unwrap();
                assert_eq!(leaf.phys_addr(), phys);
                assert_eq!(
                    leaf.flags() & (PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE),
                    PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE
                );
            }
        }
    }

    #[test]
    fn marking_mmio_alias_pair_rolls_back_first_split_if_second_allocation_fails() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let mut alloc = || {
            let frame = next * PAGE_SIZE;
            next += 1;
            Some(frame)
        };
        let mut p2v = |phys: u64| arena.ptr_of(phys);
        let virt_a = 0x0020_0000u64;
        let virt_b = 0xFFFF_8000_0020_0000u64;
        let phys = 0x0040_0000u64;

        unsafe {
            map_2m(
                0,
                virt_a,
                phys,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            map_2m(
                0,
                virt_b,
                phys,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();

            let mut allocation_attempts = 0usize;
            let mut alloc_one_then_fail = || {
                allocation_attempts += 1;
                if allocation_attempts == 1 {
                    Some(5 * PAGE_SIZE)
                } else {
                    None
                }
            };
            let mut freed = None;
            let mut free = |frame| freed = Some(frame);
            assert_eq!(
                mark_mmio_page_pair_uncached(
                    0,
                    virt_a + PAGE_SIZE,
                    virt_b + PAGE_SIZE,
                    &mut alloc_one_then_fail,
                    &mut free,
                    &mut p2v,
                ),
                Err(VmmError::OutOfFrames)
            );
            assert_eq!(freed, Some(5 * PAGE_SIZE));
            assert_eq!(
                translate(0, virt_a + PAGE_SIZE, &mut p2v),
                Some(phys + PAGE_SIZE)
            );
            assert_eq!(
                translate(0, virt_b + PAGE_SIZE, &mut p2v),
                Some(phys + PAGE_SIZE)
            );
            assert!(translate_entry(0, virt_a + PAGE_SIZE, &mut p2v)
                .unwrap()
                .is_huge());
            assert!(translate_entry(0, virt_b + PAGE_SIZE, &mut p2v)
                .unwrap()
                .is_huge());
        }
    }

    #[test]
    fn marking_mmio_splits_huge_page_and_preserves_neighbor_mapping() {
        let mut arena = MockArena::new(8);
        let mut next = 1u64;
        let mut alloc = || {
            if next >= 8 {
                return None;
            }
            let addr = next * PAGE_SIZE;
            next += 1;
            Some(addr)
        };
        let mut p2v = |p: u64| arena.ptr_of(p);
        let virt = 0x0020_0000;
        let phys = 0x0040_0000;

        unsafe {
            map_2m(
                0,
                virt,
                phys,
                PageFlags::WRITABLE | PageFlags::NO_EXECUTE | PAT_LARGE_PAGE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            let mut free = |_phys: u64| {};
            mark_mmio_page_uncached(0, virt + PAGE_SIZE, &mut alloc, &mut free, &mut p2v).unwrap();
            let mmio = translate_entry(0, virt + PAGE_SIZE, &mut p2v).unwrap();
            let neighbor = translate_entry(0, virt + 2 * PAGE_SIZE, &mut p2v).unwrap();
            assert_eq!(mmio.phys_addr(), phys + PAGE_SIZE);
            assert_eq!(
                mmio.flags() & (PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE),
                PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE
            );
            assert_eq!(
                neighbor.flags() & (PageFlags::WRITE_THROUGH | PageFlags::NO_CACHE),
                0
            );
            assert_ne!(mmio.flags() & PageFlags::NO_EXECUTE, 0);
            assert_ne!(neighbor.flags() & PageFlags::NO_EXECUTE, 0);
            assert_eq!(
                mmio.flags() & PAT_4K_PAGE,
                0,
                "UC leaf must clear the PTE PAT bit"
            );
            assert_ne!(
                neighbor.flags() & PAT_4K_PAGE,
                0,
                "neighbor must preserve the original large-page PAT index"
            );
        }
    }

    #[test]
    fn rejects_non_canonical_and_user_promotion_in_supervisor_subtree() {
        let mut arena = MockArena::new(16);
        let mut next = 1u64;
        let pml4_phys = 0u64;
        let mut alloc = || {
            if next >= 16 {
                return None;
            }
            let addr = next * PAGE_SIZE;
            next += 1;
            Some(addr)
        };
        let mut p2v = |p: u64| arena.ptr_of(p);

        unsafe {
            assert_eq!(
                map_4k(
                    pml4_phys,
                    0x0000_8000_0000_0000,
                    0x1000,
                    PageFlags::WRITABLE,
                    &mut alloc,
                    &mut p2v
                ),
                Err(VmmError::NonCanonicalVirtAddr)
            );
            assert_eq!(
                map_2m(
                    pml4_phys,
                    0x0000_8000_0020_0000,
                    0x20_0000,
                    PageFlags::WRITABLE,
                    &mut alloc,
                    &mut p2v
                ),
                Err(VmmError::NonCanonicalVirtAddr)
            );

            // Map a supervisor page in PML4[0]/PDPT[0], then reject a user mapping in the same subtree.
            map_4k(
                pml4_phys,
                0x0020_0000,
                0x0020_0000,
                PageFlags::WRITABLE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            assert_eq!(
                map_4k(
                    pml4_phys,
                    0x0040_0000,
                    0x0040_0000,
                    PageFlags::USER_ACCESSIBLE,
                    &mut alloc,
                    &mut p2v
                ),
                Err(VmmError::PrivilegeEscalation)
            );
        }
    }

    #[test]
    fn cloned_process_pml4s_isolate_user_space() {
        let mut arena = MockArena::new(32);
        let mut next = 3u64;
        let kernel_pml4 = 0u64;
        let proc_a = PAGE_SIZE;
        let proc_b = 2 * PAGE_SIZE;
        let mut alloc = || {
            if next >= 32 {
                return None;
            }
            let addr = next * PAGE_SIZE;
            next += 1;
            Some(addr)
        };
        let mut p2v = |p: u64| arena.ptr_of(p);

        const USER_VA: u64 = 0x0000_0080_0000_0000; // PML4[1]
        const KERNEL_VA: u64 = 0x0000_0000_0020_0000; // PML4[0]

        unsafe {
            map_4k(
                kernel_pml4,
                KERNEL_VA,
                0x0020_0000,
                PageFlags::WRITABLE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            assert_eq!(
                clone_kernel_pml4(kernel_pml4, kernel_pml4, &mut p2v),
                Err(VmmError::InvalidPhysAddr)
            );
            clone_kernel_pml4(kernel_pml4, proc_a, &mut p2v).unwrap();
            clone_kernel_pml4(kernel_pml4, proc_b, &mut p2v).unwrap();

            map_4k(
                proc_a,
                USER_VA,
                0x0100_0000,
                PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            assert_eq!(translate(proc_a, USER_VA, &mut p2v), Some(0x0100_0000));
            assert_eq!(translate(proc_b, USER_VA, &mut p2v), None);
            assert_eq!(translate(proc_a, KERNEL_VA, &mut p2v), Some(0x0020_0000));
            assert_eq!(translate(proc_b, KERNEL_VA, &mut p2v), Some(0x0020_0000));

            map_4k(
                proc_b,
                USER_VA,
                0x0200_0000,
                PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE,
                &mut alloc,
                &mut p2v,
            )
            .unwrap();
            assert_eq!(translate(proc_a, USER_VA, &mut p2v), Some(0x0100_0000));
            assert_eq!(translate(proc_b, USER_VA, &mut p2v), Some(0x0200_0000));
        }
    }

    #[test]
    fn mapping_rejects_parent_permissions_that_block_leaf_access() {
        let mut arena = MockArena::new(4);
        let mut p2v = |phys: u64| arena.ptr_of(phys);
        let mut allocation_calls = 0usize;
        let mut alloc = || {
            allocation_calls += 1;
            Some(3 * PAGE_SIZE)
        };
        let mut free = |_frame: u64| {};

        let cases = [
            (
                PageFlags::PRESENT,
                PageFlags::WRITABLE,
                VmmError::PrivilegeEscalation,
            ),
            (
                PageFlags::PRESENT | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                0,
                VmmError::PrivilegeEscalation,
            ),
            (
                PageFlags::PRESENT | PageFlags::WRITABLE,
                PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE,
                VmmError::PrivilegeEscalation,
            ),
        ];

        unsafe {
            for (parent_flags, leaf_flags, expected) in cases {
                let root = &mut *p2v(0);
                root.entries[pml4_index(0x4000)].set(PAGE_SIZE, parent_flags);

                assert_eq!(
                    map_4k_with_rollback(
                        0,
                        0x4000,
                        8 * PAGE_SIZE,
                        leaf_flags,
                        &mut alloc,
                        &mut free,
                        &mut p2v,
                    ),
                    Err(expected)
                );
                assert_eq!(
                    map_2m_with_rollback(
                        0, 0x20_0000, 0x40_0000, leaf_flags, &mut alloc, &mut free, &mut p2v,
                    ),
                    Err(expected)
                );
            }
        }
        assert_eq!(
            allocation_calls, 0,
            "permission failure must not allocate tables"
        );
    }

    #[test]
    fn map_4k_with_rollback_reclaims_partial_tables_on_oom() {
        const VIRT: u64 = 0x0000_0080_0020_1000;
        for fail_at in 0..3usize {
            let mut frames = [const { PageTable::new() }; 8];
            let pml4_phys = 0x10_0000u64;
            let original_root_entry = 1u64 << 9; // Non-present software-defined metadata.
            frames[0].entries[pml4_index(VIRT)].0 = original_root_entry;
            let mut alloc_count = 0usize;
            let mut freed = [0u64; 8];
            let mut freed_len = 0usize;

            let mut alloc = || {
                if alloc_count == fail_at {
                    return None;
                }
                alloc_count += 1;
                Some(pml4_phys + (alloc_count as u64) * PAGE_SIZE)
            };
            let mut free = |phys: u64| {
                freed[freed_len] = phys;
                freed_len += 1;
            };
            let mut p2v = |phys: u64| {
                let idx = ((phys - pml4_phys) / PAGE_SIZE) as usize;
                &mut frames[idx] as *mut PageTable
            };

            let res = unsafe {
                map_4k_with_rollback(
                    pml4_phys,
                    VIRT,
                    0x0040_0000,
                    PageFlags::WRITABLE,
                    &mut alloc,
                    &mut free,
                    &mut p2v,
                )
            };
            assert_eq!(res, Err(VmmError::OutOfFrames));
            assert_eq!(alloc_count, fail_at);
            assert_eq!(freed_len, alloc_count);
            for (i, &freed_phys) in freed.iter().enumerate().take(freed_len) {
                assert_eq!(
                    freed_phys,
                    pml4_phys + ((alloc_count - i) as u64) * PAGE_SIZE,
                    "4 KiB rollback must free intermediate tables in reverse allocation order"
                );
            }
            assert_eq!(frames[0].entries[pml4_index(VIRT)].0, original_root_entry);
            if alloc_count >= 1 {
                assert!(!frames[1].entries[pdpt_index(VIRT)].is_present());
            }
            if alloc_count >= 2 {
                assert!(!frames[2].entries[pd_index(VIRT)].is_present());
            }
        }
    }

    #[test]
    fn map_2m_with_rollback_reclaims_partial_tables_on_oom() {
        const VIRT: u64 = 0x0000_0080_0020_0000;
        for fail_at in 0..2usize {
            let mut frames = [const { PageTable::new() }; 8];
            let pml4_phys = 0x10_0000u64;
            let original_root_entry = 1u64 << 9; // Non-present software-defined metadata.
            frames[0].entries[pml4_index(VIRT)].0 = original_root_entry;
            let mut alloc_count = 0usize;
            let mut freed = [0u64; 8];
            let mut freed_len = 0usize;

            let mut alloc = || {
                if alloc_count == fail_at {
                    return None;
                }
                alloc_count += 1;
                Some(pml4_phys + (alloc_count as u64) * PAGE_SIZE)
            };
            let mut free = |phys: u64| {
                freed[freed_len] = phys;
                freed_len += 1;
            };
            let mut p2v = |phys: u64| {
                let idx = ((phys - pml4_phys) / PAGE_SIZE) as usize;
                &mut frames[idx] as *mut PageTable
            };

            let res = unsafe {
                map_2m_with_rollback(
                    pml4_phys,
                    VIRT,
                    0x0040_0000,
                    PageFlags::WRITABLE,
                    &mut alloc,
                    &mut free,
                    &mut p2v,
                )
            };
            assert_eq!(res, Err(VmmError::OutOfFrames));
            assert_eq!(alloc_count, fail_at);
            assert_eq!(freed_len, alloc_count);
            for (i, &freed_phys) in freed.iter().enumerate().take(freed_len) {
                assert_eq!(
                    freed_phys,
                    pml4_phys + ((alloc_count - i) as u64) * PAGE_SIZE,
                    "2 MiB rollback must free intermediate tables in reverse allocation order"
                );
            }
            assert_eq!(frames[0].entries[pml4_index(VIRT)].0, original_root_entry);
            if alloc_count >= 1 {
                assert!(!frames[1].entries[pdpt_index(VIRT)].is_present());
            }
        }
    }

    #[test]
    fn rejects_invalid_address_and_reserved_bits_in_leaf_flags() {
        let mut frames = [const { PageTable::new() }; 8];
        let max_frames = frames.len();
        let pml4_phys = 0x10_0000u64;
        let mut next = 1usize;
        let mut alloc = || {
            if next >= max_frames {
                return None;
            }
            let phys = pml4_phys + (next as u64) * PAGE_SIZE;
            next += 1;
            Some(phys)
        };
        let mut free = |_phys: u64| {};
        let mut p2v = |phys: u64| {
            let idx = ((phys - pml4_phys) / PAGE_SIZE) as usize;
            &mut frames[idx] as *mut PageTable
        };

        // 4 KiB PTE: physical address bits [51:12] (including bit 12) and reserved bit 52 must fail.
        for bad in [1u64 << 12, 1u64 << 21, 1u64 << 51, 1u64 << 52, 1u64 << 9] {
            let flags = PageFlags::WRITABLE | bad;
            assert_eq!(
                unsafe { map_4k(pml4_phys, 0x4000, 0x20_0000, flags, &mut alloc, &mut p2v,) },
                Err(VmmError::InvalidFlags)
            );
            assert_eq!(
                unsafe {
                    map_4k_with_rollback(
                        pml4_phys, 0x4000, 0x20_0000, flags, &mut alloc, &mut free, &mut p2v,
                    )
                },
                Err(VmmError::InvalidFlags)
            );
        }

        // 2 MiB PDE: bits [51:13] and reserved bit 52 must fail; bit 12 (PAT) is permitted.
        for bad in [1u64 << 13, 1u64 << 20, 1u64 << 21, 1u64 << 52] {
            let flags = PageFlags::WRITABLE | bad;
            assert_eq!(
                unsafe { map_2m(pml4_phys, 0x20_0000, 0x40_0000, flags, &mut alloc, &mut p2v,) },
                Err(VmmError::InvalidFlags)
            );
            assert_eq!(
                unsafe {
                    map_2m_with_rollback(
                        pml4_phys, 0x20_0000, 0x40_0000, flags, &mut alloc, &mut free, &mut p2v,
                    )
                },
                Err(VmmError::InvalidFlags)
            );
        }

        // Bit 12 (PAT) is valid on a 2 MiB PDE.
        assert_eq!(
            unsafe {
                map_2m_with_rollback(
                    pml4_phys,
                    0x20_0000,
                    0x40_0000,
                    PageFlags::WRITABLE | PAT_LARGE_PAGE,
                    &mut alloc,
                    &mut free,
                    &mut p2v,
                )
            },
            Ok(())
        );
    }
}
