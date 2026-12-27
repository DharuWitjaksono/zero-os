#![no_std]
#![no_main]

mod acpi_test;
mod ahci_test;
mod arch_x86;
mod cap_test;
mod fb;
mod fb_font;
mod filer_test;
mod hipc_test;
mod monitor_test;
mod pci_test;
#[cfg(feature = "pe-loader-test")]
mod pe_loader_test;
mod pe_test;
mod percpu;
mod ring3_test;
mod sched_test;
mod serial;
mod settings_test;
mod shm_test;
mod sm_test;
mod smp;
mod term_test;

use boot_info::{BootInfo, MemoryRegion};
use core::arch::asm;
use core::fmt::Write;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::addr_of;
use core::slice;
use pmm::{BitmapPmm, PAGE_SIZE};
use sync::Spinlock;
use vmm::{
    clone_kernel_pml4, map_2m_with_rollback, map_4k_with_rollback, translate, translate_entry,\n    PageFlags, PageTable, ADDR_MASK,
    HUGE_PAGE_2M_SIZE,
};

// 16_384 * 64 frames * 4 KiB = 4 GiB physical RAM coverage (384 KiB for three bitmaps in .bss).
static PMM: Spinlock<BitmapPmm<16_384>> = Spinlock::new(BitmapPmm::new());

const HIGHER_HALF_OFFSET: u64 = 0xFFFF_8000_0000_0000;
const DIRECT_MAP_BYTES: u64 = 4 * 1024 * 1024 * 1024; // 4 GiB
const MSR_IA32_EFER: u32 = 0xC000_0080;
const MSR_IA32_PAT: u32 = 0x277;
const IA32_PAT_DEFAULT: u64 = 0x0007_0406_0007_0406;
const EFER_NXE: u64 = 1 << 11;
const CR0_WP: u64 = 1 << 16;

extern "C" {
    static __kernel_start: u8;
    static __kernel_end: u8;
    static __text_start: u8;
    static __text_end: u8;
    static __rodata_start: u8;
    static __rodata_end: u8;
    static __data_start: u8;
    static __data_end: u8;
}

#[cfg(feature = "qemu-debug-exit")]
fn qemu_exit(code: u8) {
    // isa-debug-exit on port 0xF4 yields process exit code (code << 1) | 1.
    unsafe {
        asm!("out dx, al", in("dx") 0xF4u16, in("al") code, options(nomem, nostack, preserves_flags));
    }
}

fn halt_loop() -> ! {
    loop {
        unsafe {
            asm!("cli; hlt", options(nomem, nostack));
        }
    }
}

#[inline]
unsafe fn write_cr3(pml4_phys: u64) {
    asm!("mov cr3, {0}", in(reg) pml4_phys, options(nostack, preserves_flags));
}

#[inline]
unsafe fn read_cr3() -> u64 {
    let val: u64;
    asm!("mov {0}, cr3", out(reg) val, options(nomem, nostack, preserves_flags));
    val
}

#[inline]
unsafe fn rdmsr(msr: u32) -> u64 {
    let lo: u32;
    let hi: u32;
    asm!(
        "rdmsr",
        in("ecx") msr,
        out("eax") lo,
        out("edx") hi,
        options(nomem, nostack, preserves_flags)
    );
    ((hi as u64) << 32) | (lo as u64)
}

#[inline]
unsafe fn wrmsr(msr: u32, val: u64) {
    let lo = val as u32;
    let hi = (val >> 32) as u32;
    asm!(
        "wrmsr",
        in("ecx") msr,
        in("eax") lo,
        in("edx") hi,
        options(nomem, nostack, preserves_flags)
    );
}

/// # Safety
/// `pml4_phys`, `alloc_frame`, and `phys_to_virt` must reference the active kernel page tables and
/// a working physical-frame allocator for the duration of the remap.
unsafe fn mark_mmio_range_uncached<A, T>(
    pml4_phys: u64,
    phys_start: u64,
    byte_len: u64,
    alloc_frame: &mut A,
    phys_to_virt: &mut T,
) -> Result<(), vmm::VmmError>
where
    A: FnMut() -> Option<u64>,
    T: FnMut(u64) -> *mut PageTable,
{
    let phys_end = phys_start
        .checked_add(byte_len)
        .ok_or(vmm::VmmError::InvalidPhysAddr)?;
    if byte_len == 0 || phys_end > DIRECT_MAP_BYTES {
        return Err(vmm::VmmError::InvalidPhysAddr);
    }

    let mut page = phys_start & !(PAGE_SIZE - 1);
    let page_end = phys_end
        .checked_add(PAGE_SIZE - 1)
        .ok_or(vmm::VmmError::InvalidPhysAddr)?
        & !(PAGE_SIZE - 1);
    while page < page_end {
        // SAFETY: Caller guarantees this PML4, allocator, and page-table access closure are valid.
        unsafe {
            vmm::mark_mmio_page_uncached(pml4_phys, page, alloc_frame, phys_to_virt)?;
            vmm::mark_mmio_page_uncached(
                pml4_phys,
                HIGHER_HALF_OFFSET + page,
                alloc_frame,
                phys_to_virt,
            )?;
        }
        page += PAGE_SIZE;
    }
    Ok(())
}

fn mark_runtime_mmio_uncached(phys_start: u64, byte_len: u64, remote_aps: usize) {
    let phys_end = phys_start
        .checked_add(byte_len)
        .expect("MMIO range overflow");
    assert!(phys_start != 0 && byte_len != 0 && phys_end <= DIRECT_MAP_BYTES);
    let first_page = phys_start & !(PAGE_SIZE - 1);
    let last_page = (phys_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    // SAFETY: This runs after the BSP enables the kernel page tables and reads the active CR3.
    let pml4_phys = unsafe { read_cr3() & ADDR_MASK };
    let mut pmm = PMM.lock();
    let mut alloc_frame = || pmm.alloc_frame();
    let mut phys_to_virt = |phys: u64| phys as *mut PageTable;
    // SAFETY: CR3 is the valid kernel PML4, PMM supplies zeroable table frames, and the direct map
    // covers the complete checked physical range.
    unsafe {
        mark_mmio_range_uncached(
            pml4_phys,
            phys_start,
            byte_len,
            &mut alloc_frame,
            &mut phys_to_virt,
        )
    }
    .expect("failed to set uncached MMIO page attributes");
    drop(pmm);

    let mut page = first_page;
    while page < last_page {
        for virt in [page, HIGHER_HALF_OFFSET + page] {
            if remote_aps != 0 {
                // SAFETY: The MMIO page table changes are already visible to every cloned kernel
                // PML4; the IPI handler only invalidates this address and acknowledges the shootdown.
                unsafe { arch_x86::trigger_tlb_shootdown(virt, remote_aps) }
                    .expect("MMIO TLB shootdown failed");
            }
        }
        page += PAGE_SIZE;
    }
}

#[inline]
unsafe fn cpu_supports_nx() -> bool {
    let max_ext: u32;
    asm!(
        "push rbx",
        "cpuid",
        "pop rbx",
        inout("eax") 0x8000_0000u32 => max_ext,
        lateout("ecx") _,
        lateout("edx") _,
        options(nomem, preserves_flags)
    );
    if max_ext < 0x8000_0001 {
        return false;
    }
    let edx: u32;
    asm!(
        "push rbx",
        "cpuid",
        "pop rbx",
        inout("eax") 0x8000_0001u32 => _,
        lateout("ecx") _,
        lateout("edx") edx,
        options(nomem, preserves_flags)
    );
    (edx & (1 << 20)) != 0
}

#[inline]
unsafe fn enable_nxe_and_wp() -> (bool, bool) {
    let mut nxe_enabled = false;
    if cpu_supports_nx() {
        let efer = rdmsr(MSR_IA32_EFER);
        if (efer & EFER_NXE) == 0 {
            wrmsr(MSR_IA32_EFER, efer | EFER_NXE);
        }
        nxe_enabled = (rdmsr(MSR_IA32_EFER) & EFER_NXE) != 0;
    }

    let cr0: u64;
    asm!("mov {0}, cr0", out(reg) cr0, options(nomem, nostack, preserves_flags));
    if (cr0 & CR0_WP) == 0 {
        asm!("mov cr0, {0}", in(reg) cr0 | CR0_WP, options(nostack, preserves_flags));
    }
    let cr0_after: u64;
    asm!("mov {0}, cr0", out(reg) cr0_after, options(nomem, nostack, preserves_flags));
    let wp_enabled = (cr0_after & CR0_WP) != 0;

    (nxe_enabled, wp_enabled)
}

fn init_memory_and_switch_cr3(boot_info: &BootInfo, boot_info_ptr: *const BootInfo) {
    let regions = unsafe {
        slice::from_raw_parts(
            boot_info.memory_map_addr as *const MemoryRegion,
            boot_info.memory_map_entries as usize,
        )
    };

    let mut pmm = PMM.lock();
    pmm.init_from_regions(regions);

    let k_start = addr_of!(__kernel_start) as u64;
    let k_end = addr_of!(__kernel_end) as u64;
    let text_start = addr_of!(__text_start) as u64;
    let text_end = addr_of!(__text_end) as u64;
    let rodata_start = addr_of!(__rodata_start) as u64;
    let rodata_end = addr_of!(__rodata_end) as u64;
    let data_start = addr_of!(__data_start) as u64;
    let data_end = addr_of!(__data_end) as u64;

    pmm.reserve_range(k_start, k_end);

    let stack_start = boot_info
        .kernel_stack_top
        .saturating_sub(boot_info.kernel_stack_size);
    pmm.reserve_range(stack_start, boot_info.kernel_stack_top);

    let bi_start = boot_info_ptr as u64;
    let bi_end = bi_start.saturating_add(size_of::<BootInfo>() as u64);
    pmm.reserve_range(bi_start, bi_end);

    let mmap_bytes = boot_info
        .memory_map_entries
        .saturating_mul(size_of::<MemoryRegion>() as u64);
    pmm.reserve_range(
        boot_info.memory_map_addr,
        boot_info.memory_map_addr.saturating_add(mmap_bytes),
    );

    let test_frame = pmm
        .alloc_frame()
        .expect("PMM failed to allocate test frame");
    assert!(test_frame != 0 && (test_frame & (PAGE_SIZE - 1)) == 0);
    pmm.free_frame(test_frame)
        .expect("PMM failed to free test frame");

    let _ = writeln!(
        serial::SerialPort,
        "PMM: usable={} free={} kernel=0x{:x}..0x{:x} alloc_test=0x{:x} ok",
        pmm.total_usable_frames(),
        pmm.free_frames(),
        k_start,
        k_end,
        test_frame
    );

    let (nxe_enabled, wp_enabled) = unsafe { enable_nxe_and_wp() };
    let nx_flag = if nxe_enabled {
        PageFlags::NO_EXECUTE
    } else {
        0
    };

    // Build new page tables: 4 GiB identity map + 4 GiB higher-half direct map.
    // Split the 2 MiB window containing the kernel (0x200000..0x400000) into 4 KiB pages
    // to enforce strict W^X permissions (RX / RO+NX / RW+NX).
    let pml4_phys = pmm
        .alloc_frame()
        .expect("VMM failed to allocate PML4 frame");
    unsafe {
        core::ptr::write_bytes(pml4_phys as *mut u8, 0, PAGE_SIZE as usize);
    }
    let mut table_count = 0usize;
    // Both closures share the PMM guard through a raw pointer so allocation and rollback-free
    // callbacks can be passed together without overlapping Rust mutable borrows.
    let pmm_ptr = &mut *pmm as *mut BitmapPmm<16_384>;
    let mut alloc_table = || -> Option<u64> {
        let frame = unsafe { (*pmm_ptr).alloc_frame() }?;
        table_count += 1;
        Some(frame)
    };
    let mut free_table = |frame| unsafe {
        (*pmm_ptr)
            .free_frame(frame)
            .expect("VMM rollback failed to return a page-table frame to PMM");
    };
    let mut p2v = |phys: u64| phys as *mut PageTable;

    let kernel_window_start = k_start & !(HUGE_PAGE_2M_SIZE - 1);
    let kernel_window_end = kernel_window_start + HUGE_PAGE_2M_SIZE;
    assert!(k_end <= kernel_window_end);

    let mut offset = 0u64;
    while offset < DIRECT_MAP_BYTES {
        unsafe {
            if offset == kernel_window_start {
                let mut page = kernel_window_start;
                while page < kernel_window_end {
                    let flags = if page >= text_start && page < text_end {
                        0 // R+X (read-only executable)
                    } else if page >= rodata_start && page < rodata_end {
                        nx_flag // R+NX (read-only non-executable)
                    } else {
                        PageFlags::WRITABLE | nx_flag // R+W+NX
                    };
                                        map_4k_with_rollback(
                                            pml4_phys,
                                            page,
                                            page,
                                            flags,
                                            &mut alloc_table,
                                            &mut free_table,
                                            &mut p2v,
                                        )
                        .expect("VMM kernel map_4k failed");
                                        map_4k_with_rollback(
                                            pml4_phys,
                                            HIGHER_HALF_OFFSET + page,
                                            page,
                                            flags,
                                            &mut alloc_table,
                                            &mut free_table,
                                            &mut p2v,
                                        )
                    .expect("VMM higher-half kernel map_4k failed");
                    page += PAGE_SIZE;
                }
            } else if offset == 0 {
                let mut page = 0u64;
                while page < HUGE_PAGE_2M_SIZE {
                    // Leave the single AP SIPI trampoline page (0x8000) executable so
                    // APs do not take an NX #PF right after setting CR0.PG = 1.
                    let flags = if page == smp::TRAMPOLINE_PHYS {
                        PageFlags::WRITABLE
                    } else {
                        PageFlags::WRITABLE | nx_flag
                    };
                                        map_4k_with_rollback(
                                            pml4_phys,
                                            page,
                                            page,
                                            flags,
                                            &mut alloc_table,
                                            &mut free_table,
                                            &mut p2v,
                                        )
                        .expect("VMM low 2M map_4k failed");
                    page += PAGE_SIZE;
                }
                                map_2m_with_rollback(
                                    pml4_phys,
                                    HIGHER_HALF_OFFSET,
                                    0,
                                    PageFlags::WRITABLE | nx_flag,
                                    &mut alloc_table,
                                    &mut free_table,
                                    &mut p2v,
                                )
                .expect("VMM higher-half low 2M map_2m failed");
            } else {
                                map_2m_with_rollback(
                                    pml4_phys,
                                    offset,
                                    offset,
                                    PageFlags::WRITABLE | nx_flag,
                                    &mut alloc_table,
                                    &mut free_table,
                                    &mut p2v,
                                )
                .expect("VMM identity map_2m failed");
                                map_2m_with_rollback(
                                    pml4_phys,
                                    HIGHER_HALF_OFFSET + offset,
                                    offset,
                                    PageFlags::WRITABLE | nx_flag,
                                    &mut alloc_table,
                                    &mut free_table,
                                    &mut p2v,
                                )
                .expect("VMM higher-half map_2m failed");
            }
        }
        offset += HUGE_PAGE_2M_SIZE;
    }

    unsafe {
        let hh_kernel = translate(pml4_phys, HIGHER_HALF_OFFSET + k_start, &mut p2v)
            .expect("VMM higher-half kernel translate failed");
        assert_eq!(hh_kernel, k_start);

        if boot_info.framebuffer.addr != 0 && boot_info.framebuffer.addr < DIRECT_MAP_BYTES {
            let fb_phys = translate(pml4_phys, boot_info.framebuffer.addr, &mut p2v)
                .expect("VMM framebuffer translate failed");
            assert_eq!(fb_phys, boot_info.framebuffer.addr);
        }

        // Activate the new CR3, then verify higher-half aliasing and leaf permissions.
        write_cr3(pml4_phys);
        wrmsr(MSR_IA32_PAT, IA32_PAT_DEFAULT);
        assert_eq!(rdmsr(MSR_IA32_PAT), IA32_PAT_DEFAULT);
        if boot_info.framebuffer.addr != 0
            && boot_info.framebuffer.size != 0
            && boot_info.framebuffer.addr < DIRECT_MAP_BYTES
        {
            // SAFETY: The new PML4 is active, the allocator owns its frames, and framebuffer
            // memory lies in the mapped direct-map window.
            mark_mmio_range_uncached(
                pml4_phys,
                boot_info.framebuffer.addr,
                boot_info.framebuffer.size,
                &mut alloc_table,
                &mut p2v,
            )
            .expect("failed to set framebuffer uncached memory type");
        }
        let active_cr3 = read_cr3() & ADDR_MASK;
        assert_eq!(active_cr3, pml4_phys);

        let id_byte = core::ptr::read_volatile(k_start as *const u8);
        let hh_byte = core::ptr::read_volatile((HIGHER_HALF_OFFSET + k_start) as *const u8);
        assert_eq!(id_byte, hh_byte);

        let text_e = translate_entry(pml4_phys, text_start, &mut p2v).expect("text entry missing");
        let ro_e =
            translate_entry(pml4_phys, rodata_start, &mut p2v).expect("rodata entry missing");
        let data_e = translate_entry(pml4_phys, data_start, &mut p2v).expect("data entry missing");

        assert!((text_e.flags() & PageFlags::WRITABLE) == 0);
        assert!((text_e.flags() & PageFlags::NO_EXECUTE) == 0);
        assert!((ro_e.flags() & PageFlags::WRITABLE) == 0);
        assert!((ro_e.flags() & PageFlags::NO_EXECUTE) == nx_flag);
        assert!((data_e.flags() & PageFlags::WRITABLE) != 0);
        assert!((data_e.flags() & PageFlags::NO_EXECUTE) == nx_flag);
        assert!(data_end > data_start);

        let hh_text_e = translate_entry(pml4_phys, HIGHER_HALF_OFFSET + text_start, &mut p2v)
            .expect("hh text entry missing");
        let hh_ro_e = translate_entry(pml4_phys, HIGHER_HALF_OFFSET + rodata_start, &mut p2v)
            .expect("hh rodata entry missing");
        assert!((hh_text_e.flags() & PageFlags::WRITABLE) == 0);
        assert!((hh_text_e.flags() & PageFlags::NO_EXECUTE) == 0);
        assert!((hh_ro_e.flags() & PageFlags::WRITABLE) == 0);
        assert!((hh_ro_e.flags() & PageFlags::NO_EXECUTE) == nx_flag);

        let _ = writeln!(
            serial::SerialPort,
            "VMM: cr3=0x{:x} id_map=4GiB hh_alias_ok={} tables={} ok",
            active_cr3,
            id_byte == hh_byte,
            table_count
        );
        let _ = writeln!(
            serial::SerialPort,
            "SEC: nxe={} wp={} text=RX rodata=RO+NX data=RW+NX ok",
            nxe_enabled,
            wp_enabled
        );
    }
}

#[cfg(all(feature = "desktop", not(feature = "qemu-debug-exit")))]
fn run_desktop_shell(
    mut decoder: zero_shell::input::Set1Decoder,
    appearance: zero_shell::oobe::AppearanceMode,
) -> ! {
    let mut shell = zero_shell::ShellState::new(3);
    shell.activate_focused();
    let _ = writeln!(
        serial::SerialPort,
        "DESKTOP: shell=ready appearance={appearance:?} workspace={}",
        shell.active_ws + 1
    );
    let _ = fb::paint_shell(&shell, appearance);
    loop {
        // SAFETY: The IDT/PIC keyboard handler is installed; interrupts are masked only while
        // checking the ring so a pending IRQ cannot be lost before `sti; hlt`.
        unsafe {
            asm!("cli", options(nomem, nostack));
        }
        let scancode = arch_x86::pop_scancode();
        if scancode.is_none() {
            // SAFETY: STI's interrupt shadow makes the following HLT atomic with enabling IRQs.
            unsafe {
                asm!("sti", "hlt", options(nomem, nostack));
            }
            continue;
        }
        // SAFETY: The keyboard handler and IDT are initialized before entering this loop.
        unsafe {
            asm!("sti", options(nomem, nostack));
        }
        if let Some(scancode) = scancode {
            let Some(key) = decoder.push_byte(scancode) else {
                continue;
            };
            let changed = match key {
                zero_shell::input::ShellKey::ArrowLeft | zero_shell::input::ShellKey::ShiftTab => {
                    shell.move_focus(-1);
                    true
                }
                zero_shell::input::ShellKey::ArrowRight | zero_shell::input::ShellKey::Tab => {
                    shell.move_focus(1);
                    true
                }
                zero_shell::input::ShellKey::Enter | zero_shell::input::ShellKey::Space => {
                    shell.activate_focused();
                    true
                }
                zero_shell::input::ShellKey::ContextMenu => {
                    shell.open_context_anchor(0);
                    true
                }
                zero_shell::input::ShellKey::Escape => shell.close_topmost_layer(),
                _ => false,
            };
            if changed {
                let _ = fb::paint_shell(&shell, appearance);
            }
        }
    }
}

/// Kernel entry point called by the UEFI bootloader.
///
/// # Safety
/// `boot_info_ptr` must be null or point to a valid, initialized `BootInfo`
/// structure that remains readable for the kernel handoff.
#[no_mangle]
pub unsafe extern "sysv64" fn _start(boot_info_ptr: *const BootInfo) -> ! {
    serial::SerialPort::init();
    serial::print_line("ZERO_KERNEL_ENTRY");

    if boot_info_ptr.is_null() {
        panic!("BootInfo pointer is null");
    }

    let boot_info = unsafe { &*boot_info_ptr };
    if !boot_info.is_valid() {
        panic!("Invalid BootInfo handoff");
    }

    let _ = writeln!(
        serial::SerialPort,
        "INFO: stack_top=0x{:x} stack_size={} mmap_entries={} rsdp=0x{:x} fb=0x{:x}",
        boot_info.kernel_stack_top,
        boot_info.kernel_stack_size,
        boot_info.memory_map_entries,
        boot_info.rsdp_addr,
        boot_info.framebuffer.addr
    );

    init_memory_and_switch_cr3(boot_info, boot_info_ptr);
    let (cpu_id, gs_base_ok) = unsafe { percpu::init_cpu(0, 0) };
    assert!(cpu_id == 0 && gs_base_ok, "BSP PerCpu/GS_BASE init failed");
    let pmm_lock_ok = {
        let g = PMM.try_lock().expect("PMM try_lock failed");
        let rejected = PMM.try_lock().is_none();
        drop(g);
        rejected && !PMM.is_locked()
    };
    assert!(pmm_lock_ok, "PMM Spinlock contention check failed");
    let _ = writeln!(
        serial::SerialPort,
        "SMP_PREP: percpu_id={} gs_base_ok={} pmm_lock={} ok",
        cpu_id,
        gs_base_ok,
        if pmm_lock_ok { "ok" } else { "fail" }
    );
    let fb_ok = fb::init(&boot_info.framebuffer);
    fb::checkpoint(0, "01 FB OK");
    if fb_ok {
        let _ = writeln!(
            serial::SerialPort,
            "FB: addr=0x{:x} {}x{} bpp={} ready=true ok",
            boot_info.framebuffer.addr,
            boot_info.framebuffer.width,
            boot_info.framebuffer.height,
            boot_info.framebuffer.bytes_per_pixel
        );
    }

    let timer_ticks = arch_x86::init_gdt_tss_idt_and_timer();
    let _ = writeln!(
        serial::SerialPort,
        "INT: gdt=ok idt=ok timer_ticks={} ok",
        timer_ticks
    );

    let (switches, a_steps, b_steps) = sched_test::run_scheduler_self_test();
    let _ = writeln!(
        serial::SerialPort,
        "SCHED: tasks=2 switches={} a={} b={} ok",
        switches,
        a_steps,
        b_steps
    );

    let live = cap_test::run_cap_self_test();
    let _ = writeln!(
        serial::SerialPort,
        "CAP: insert=ok attenuate=ok stale_reject=ok live={} ok",
        live
    );

    let (written, zero_copy) = hipc_test::run_hipc_self_test();
    let _ = writeln!(
        serial::SerialPort,
        "HIPC: tls=0x100 bytes={} zero_copy={} bounds_reject=ok ok",
        written,
        zero_copy
    );

    let (sm_count, sm_dup_reject, sm_auth_reject) = sm_test::run_sm_self_test();
    let _ = writeln!(
        serial::SerialPort,
        "SM: reg=ok get=ok dup_reject={} auth_reject={} count={} ok",
        sm_dup_reject,
        sm_auth_reject,
        sm_count
    );

    fb::checkpoint(1, "02 ACPI");
    let acpi_info = acpi_test::run_acpi_self_test(boot_info.rsdp_addr);
    let (lapics, ioapics, lapic_addr, ioapic_addr) =
        acpi_info
            .madt
            .map_or((0, 0, lapic::DEFAULT_LAPIC_BASE, 0), |m| {
                (
                    m.local_apic_count,
                    m.io_apic_count,
                    m.local_apic_addr as u64,
                    m.io_apic_addr,
                )
            });
    let ecam = acpi_info.mcfg.map_or(0, |m| m.base_addr);
    let _ = writeln!(
        serial::SerialPort,
        "ACPI: rev={} tables={} lapic={} ioapic={} ecam=0x{:x} fadt={} ok",
        acpi_info.revision,
        acpi_info.table_count,
        lapics,
        ioapics,
        ecam,
        acpi_info.has_fadt
    );

    if lapic_addr != 0 {
        mark_runtime_mmio_uncached(lapic_addr, PAGE_SIZE, 0);
    }
    if ioapic_addr != 0 {
        mark_runtime_mmio_uncached(u64::from(ioapic_addr), PAGE_SIZE, 0);
    }
    if ecam != 0 {
        mark_runtime_mmio_uncached(ecam, 1 << 20, 0);
    }

    let mut online_aps = 0usize;
    let bsp_apic_id = unsafe {
        fb::checkpoint(2, "03 LAPIC");
        lapic::enable(lapic_addr, 0xFF).expect("LAPIC enable failed");
        lapic::current_apic_id(lapic_addr).expect("LAPIC ID read failed")
    };
    let lapic_ver = unsafe { lapic::version(lapic_addr).expect("LAPIC version read failed") };
    let _ = writeln!(
        serial::SerialPort,
        "LAPIC: base=0x{:x} id={} ver=0x{:x} enabled=true madt_cpus={} ioapic_addr=0x{:x} ok",
        lapic_addr,
        bsp_apic_id,
        lapic_ver,
        lapics,
        ioapic_addr
    );

    if let Some(madt) = acpi_info.madt {
        let pml4_phys = unsafe { read_cr3() & ADDR_MASK };
        fb::checkpoint(3, "04 SMP");
        let smp_res = unsafe { smp::bring_up_aps(lapic_addr, bsp_apic_id, madt, pml4_phys) };
        online_aps = smp_res.online_cpus.saturating_sub(1);
        let expected_cnt = (smp_res.expected_cpus as u64) * 1000;
        fb::checkpoint(6, "04a SMP RET");
        let ap_ok = smp_res.online_cpus == smp_res.expected_cpus
            && smp_res.atomic_count == expected_cnt
            && smp_res.lock_count == expected_cnt;
        assert!(ap_ok, "SMP AP bring-up or contention check failed");
        // Drop write and execute permissions on the AP trampoline page now that all APs are parked.
        unsafe {
            let nx_flag = if cpu_supports_nx() {
                PageFlags::NO_EXECUTE
            } else {
                0
            };
            let mut p2v = |phys: u64| phys as *mut PageTable;
            let mut alloc_unused = || -> Option<u64> { None };
            // No intermediate table can be allocated for this existing trampoline path.
            let mut free_unused = |_phys: u64| {\n                panic!("unexpected trampoline page-table rollback allocation");\n            };
            vmm::unmap_4k(pml4_phys, smp::TRAMPOLINE_PHYS, &mut p2v)
                .expect("failed to unmap AP trampoline page");
                        map_4k_with_rollback(
                            pml4_phys,
                            smp::TRAMPOLINE_PHYS,
                            smp::TRAMPOLINE_PHYS,
                            nx_flag,
                            &mut alloc_unused,
                            &mut free_unused,
                            &mut p2v,
                        )
            .expect("failed to remap AP trampoline RO+NX");
            let entry = translate_entry(pml4_phys, smp::TRAMPOLINE_PHYS, &mut p2v)
                .expect("AP trampoline entry missing");
            assert_eq!(entry.flags() & PageFlags::WRITABLE, 0);
            assert_eq!(entry.flags() & nx_flag, nx_flag);
        }
        fb::checkpoint(7, "04b REMAP OK");
        let expected_aps = smp_res.online_cpus.saturating_sub(1);
        fb::checkpoint(8, "04c TLB");
        let tlb_acks =
            unsafe { arch_x86::trigger_tlb_shootdown(smp::TRAMPOLINE_PHYS, expected_aps) }
                .expect("TLB shootdown failed across APs");
        fb::checkpoint(9, "04d TMR");
        let lapic_ticks = unsafe { arch_x86::verify_bsp_lapic_timer(lapic_addr) };
        #[cfg(feature = "qemu-debug-exit")]
        assert!(lapic_ticks >= 3, "BSP LAPIC timer did not fire 3 ticks");
        #[cfg(not(feature = "qemu-debug-exit"))]
        if lapic_ticks < 3 {
            serial::print_line("LAPIC_TIMER: <3 ticks (skip on bare-metal)");
        }
        let _ = writeln!(
            serial::SerialPort,
            "SMP: online={} madt={} atomic_cnt={} lock_cnt={} ap_ok={} ok",
            smp_res.online_cpus,
            smp_res.expected_cpus,
            smp_res.atomic_count,
            smp_res.lock_count,
            ap_ok
        );
        let _ = writeln!(
            serial::SerialPort,
            "TLB_LAPIC: tlb_acks={} expected={} lapic_ticks={} ok",
            tlb_acks,
            expected_aps,
            lapic_ticks
        );
        let (pmm_usable_pages, pmm_free_pages) = {
            let pmm = PMM.lock();
            (pmm.total_usable_frames() as u64, pmm.free_frames() as u64)
        };
        let (mon_used_pct, mon_ro_reject) = monitor_test::run_monitor_self_test(
            smp_res.online_cpus as u32,
            smp_res.expected_cpus as u32,
            sm_count as u32,
            pmm_usable_pages,
            pmm_free_pages,
            timer_ticks,
            lapic_ticks,
        );
        let _ = writeln!(
            serial::SerialPort,
            "MONITOR: cpus={}/{} services={} used_pct={} ro_reject={} ok",
            smp_res.online_cpus,
            smp_res.expected_cpus,
            sm_count,
            mon_used_pct,
            mon_ro_reject
        );
        let (term_lines, term_cap_ro_reject, term_ctrl_reject) = term_test::run_term_self_test();
        let _ = writeln!(
            serial::SerialPort,
            "TERM: lines={} echo=ok cap_ro_reject={} ctrl_reject={} ok",
            term_lines,
            term_cap_ro_reject,
            term_ctrl_reject
        );
        let (
            settings_values,
            settings_roundtrip,
            settings_ro_reject,
            settings_bad_val_reject,
            settings_unknown_key_reject,
        ) = settings_test::run_settings_self_test();
        let _ = writeln!(
            serial::SerialPort,
            "SETTINGS: roundtrip={} ro_reject={} bad_val_reject={} unknown_key_reject={} appearance={} high_contrast={} reduced_motion={} ok",
            if settings_roundtrip { "ok" } else { "fail" },
            settings_ro_reject,
            settings_bad_val_reject,
            settings_unknown_key_reject,
            settings_values[0],
            settings_values[1],
            settings_values[2]
        );
        filer_test::run_filer_self_test();
        serial::print_line("FILER: list=ok stat=ok read=ok traversal_reject=true ro_reject=true oob_reject=true not_found_reject=true ok");
        pe_test::run_pe_self_test();
        serial::print_line("PE: valid=ok section=ok dos_magic_reject=true machine_reject=true signature_reject=true truncation_reject=true entrypoint_reject=true section_limit_reject=true ok");
    }

    fb::checkpoint(10, "04e POST");
    let (shm_bytes, shm_ro_denied, shm_oob_denied) = shm_test::run_shm_self_test();
    let _ = writeln!(
        serial::SerialPort,
        "SHM: page=4096 sector={} ro_reject={} oob_reject={} ok",
        shm_bytes,
        shm_ro_denied,
        shm_oob_denied
    );

    fb::checkpoint(11, "05 PCI");
    let pci_info = pci_test::run_pci_self_test(ecam);
    if let Some(ahci) = pci_info.ahci {
        mark_runtime_mmio_uncached(ahci.bar5_mmio_base() as u64, 0x2000, online_aps);
        let _ = writeln!(
            serial::SerialPort,
            "PCI: funcs={} ahci={:02x}:{:02x}.{} vid=0x{:04x} did=0x{:04x} abar=0x{:x} ok",
            pci_info.function_count,
            ahci.bus,
            ahci.device,
            ahci.function,
            ahci.vendor_id,
            ahci.device_id,
            ahci.bar5_mmio_base()
        );
        fb::checkpoint(12, "06 AHCI");
        let (ahci_port, fat_lba, bpb, efi_dir) =
            ahci_test::run_ahci_ro_test(ahci.bar5_mmio_base() as u64);
        let _ = writeln!(
            serial::SerialPort,
            "AHCI: port={} lba={} sig=0xaa55 bps={} spc={} fats={} fat32={} efi_dir={} ok",
            ahci_port,
            fat_lba,
            bpb.bytes_per_sector,
            bpb.sectors_per_cluster,
            bpb.num_fats,
            bpb.is_fat32(),
            efi_dir
        );
    } else {
        #[cfg(feature = "qemu-debug-exit")]
        panic!("AHCI controller not found on PCIe Bus 0");
        #[cfg(not(feature = "qemu-debug-exit"))]
        serial::print_line("AHCI: not found (skip on bare-metal)");
    }

    fb::checkpoint(13, "07 NET");
    if let Some(vnet) = pci_info.virtio_net {
        static mut RX_QUEUE: virtio_net::LegacyVirtQueue = virtio_net::LegacyVirtQueue::new();
        static mut TX_QUEUE: virtio_net::LegacyVirtQueue = virtio_net::LegacyVirtQueue::new();
        static mut NET_BUFS: virtio_net::VirtioNetDmaBuffers =
            virtio_net::VirtioNetDmaBuffers::new();
        let io_base = vnet
            .bar0_io_base()
            .expect("VirtIO-net legacy I/O BAR0 missing");
        unsafe {
            pci::enable_bus_master(ecam, vnet.bus, vnet.device, vnet.function)
                .expect("failed to enable VirtIO-net bus master");
        }
        let (mac, gw_mac) = unsafe {
            virtio_net::probe_arp_and_icmp_legacy_io(
                io_base,
                [10, 0, 2, 15],
                [10, 0, 2, 2],
                core::ptr::addr_of_mut!(RX_QUEUE),
                core::ptr::addr_of_mut!(TX_QUEUE),
                core::ptr::addr_of_mut!(NET_BUFS),
            )
        }
        .expect("VirtIO-net ARP/ICMP probe failed");
        let smoltcp_ok = virtio_net::smoltcp_init_ok(mac, [10, 0, 2, 15], [10, 0, 2, 2]);
        assert!(smoltcp_ok, "smoltcp no_std interface init failed");
        unsafe {
            virtio_net::probe_smoltcp_icmp_legacy_io(
                io_base,
                [10, 0, 2, 15],
                [10, 0, 2, 2],
                core::ptr::addr_of_mut!(RX_QUEUE),
                core::ptr::addr_of_mut!(TX_QUEUE),
                core::ptr::addr_of_mut!(NET_BUFS),
            )
        }
        .expect("smoltcp live VirtIO-net ICMP echo failed");
        let (_dhcp_mac, dhcp_ip, dhcp_gw) = unsafe {
            virtio_net::probe_smoltcp_dhcp_legacy_io(
                io_base,
                core::ptr::addr_of_mut!(RX_QUEUE),
                core::ptr::addr_of_mut!(TX_QUEUE),
                core::ptr::addr_of_mut!(NET_BUFS),
            )
        }
        .expect("smoltcp DHCPv4 lease failed");
        unsafe {
            virtio_net::probe_smoltcp_tcp_echo_legacy_io(
                io_base,
                dhcp_ip,
                dhcp_gw,
                [10, 0, 2, 100],
                7777,
                core::ptr::addr_of_mut!(RX_QUEUE),
                core::ptr::addr_of_mut!(TX_QUEUE),
                core::ptr::addr_of_mut!(NET_BUFS),
            )
        }
        .expect("smoltcp TCP echo failed");
        let b = mac.0;
        let g = gw_mac.0;
        let _ = writeln!(
            serial::SerialPort,
            "NET: virtio={:02x}:{:02x}.{} vid=0x{:04x} did=0x{:04x} io=0x{:x} mac={:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} arp_gw=10.0.2.2 gw_mac={:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} icmp_gw=10.0.2.2 smoltcp=ok smoltcp_icmp=ok dhcp={}.{}.{}.{} dhcp_gw={}.{}.{}.{} smoltcp_tcp=ok ok",
            vnet.bus,
            vnet.device,
            vnet.function,
            vnet.vendor_id,
            vnet.device_id,
            io_base,
            b[0],
            b[1],
            b[2],
            b[3],
            b[4],
            b[5],
            g[0],
            g[1],
            g[2],
            g[3],
            g[4],
            g[5],
            dhcp_ip[0],
            dhcp_ip[1],
            dhcp_ip[2],
            dhcp_ip[3],
            dhcp_gw[0],
            dhcp_gw[1],
            dhcp_gw[2],
            dhcp_gw[3]
        );
    } else {
        #[cfg(feature = "qemu-debug-exit")]
        panic!("VirtIO-net controller not found on PCIe Bus 0");
        #[cfg(not(feature = "qemu-debug-exit"))]
        serial::print_line("NET: virtio-net not found (skip on bare-metal)");
    }

    // Ring 3 hardware isolation self-test (PML4[1], completely outside 4 GiB kernel identity map).
    let (user_code_va, user_stack_top) = unsafe {
        const USER_CODE_VA: u64 = 0x0000_0080_0000_0000;
        const USER_STACK_VA: u64 = 0x0000_0080_0001_0000;
        let pml4_phys = read_cr3() & ADDR_MASK;
        let mut pmm = PMM.lock();
        let code_phys = pmm.alloc_frame().expect("PMM alloc user code frame failed");
        let stack_phys = pmm
            .alloc_frame()
            .expect("PMM alloc user stack frame failed");
        core::ptr::write_bytes(code_phys as *mut u8, 0, PAGE_SIZE as usize);
        core::ptr::write_bytes(stack_phys as *mut u8, 0, PAGE_SIZE as usize);
        let code_slice = slice::from_raw_parts_mut(code_phys as *mut u8, PAGE_SIZE as usize);
        ring3_test::write_user_stub(code_slice, ring3_test::secret_va());

        let pmm_ptr = &mut *pmm as *mut BitmapPmm<16_384>;
        let mut alloc_table = || unsafe { (*pmm_ptr).alloc_frame() };
        let mut free_table = |frame| unsafe {
            (*pmm_ptr)
                .free_frame(frame)
                .expect("VMM rollback failed to return a page-table frame to PMM");
        };
        let mut p2v = |phys: u64| phys as *mut PageTable;
                map_4k_with_rollback(
                    pml4_phys,
                    USER_CODE_VA,
                    code_phys,
                    PageFlags::USER_ACCESSIBLE,
                    &mut alloc_table,
                    &mut free_table,
                    &mut p2v,
                )
        .expect("VMM map user code failed");
                map_4k_with_rollback(
                    pml4_phys,
                    USER_STACK_VA,
                    stack_phys,
                    PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                    &mut alloc_table,
                    &mut free_table,
                    &mut p2v,
                )
        .expect("VMM map user stack failed");
        write_cr3(pml4_phys);
        (USER_CODE_VA, USER_STACK_VA + PAGE_SIZE)
    };
    fb::checkpoint(14, "08a ISOL");
    let r3 = unsafe { ring3_test::run_ring3_isolation_test(user_code_va, user_stack_top) };
    assert!(r3.pf_caught, "Ring 3 supervisor read did not fault");
    assert_eq!(r3.syscall_ret, 0xA5A5, "Ring 3 syscall/sysret mismatch");
    assert_eq!(r3.pf_err & 0x5, 0x5, "Ring 3 #PF missing U/S violation");
    assert_eq!(r3.bad_ptr_rejected, 3, "Ring 3 bad ptr checks mismatch");
    let _ = writeln!(
        serial::SerialPort,
        "RING3: cpl=3 syscall=0x{:x} bad_ptr_reject={} pf_vec=14 pf_err=0x{:x} user_read_kernel=denied ok",
        r3.syscall_ret,
        r3.bad_ptr_rejected,
        r3.pf_err
    );

    // Stage 6 PR 1 (single-core / BSP): two isolated Ring 3 processes with distinct CR3 page
    // tables cloned from the kernel PML4. Process B maps a private secret page that is unmapped
    // in Process A; Process A reading that VA must trigger a user not-present #PF (err_code = 0x4)
    // without crashing the kernel or corrupting Process B's data.
    unsafe {
        const PROC_CODE_VA: u64 = 0x0000_0080_0000_0000;
        const PROC_STACK_VA: u64 = 0x0000_0080_0001_0000;
        const PROC_B_SECRET_VA: u64 = 0x0000_0080_0002_0000;
        const PROC_B_MAGIC: u64 = 0xB00B_5EED_1234_5678u64;

        let kernel_pml4 = read_cr3() & ADDR_MASK;
        let (proc_a_pml4, proc_b_pml4, b_code_phys, b_secret_phys) = {
            let mut pmm = PMM.lock();
            let proc_a_pml4 = pmm.alloc_frame().expect("PMM alloc proc A PML4 failed");
            let proc_b_pml4 = pmm.alloc_frame().expect("PMM alloc proc B PML4 failed");
            let a_code_phys = pmm.alloc_frame().expect("PMM alloc proc A code failed");
            let a_stack_phys = pmm.alloc_frame().expect("PMM alloc proc A stack failed");
            let b_code_phys = pmm.alloc_frame().expect("PMM alloc proc B code failed");
            let b_stack_phys = pmm.alloc_frame().expect("PMM alloc proc B stack failed");
            let b_secret_phys = pmm.alloc_frame().expect("PMM alloc proc B secret failed");

            for f in [
                proc_a_pml4,
                proc_b_pml4,
                a_code_phys,
                a_stack_phys,
                b_code_phys,
                b_stack_phys,
                b_secret_phys,
            ] {
                core::ptr::write_bytes(f as *mut u8, 0, PAGE_SIZE as usize);
            }

            core::ptr::write_volatile(b_secret_phys as *mut u64, PROC_B_MAGIC);
            let a_code = slice::from_raw_parts_mut(a_code_phys as *mut u8, PAGE_SIZE as usize);
            let b_code = slice::from_raw_parts_mut(b_code_phys as *mut u8, PAGE_SIZE as usize);
            ring3_test::write_user_read_and_exit_stub(a_code, PROC_B_SECRET_VA);
            ring3_test::write_user_read_and_exit_stub(b_code, PROC_B_SECRET_VA);

            let pmm_ptr = &mut *pmm as *mut BitmapPmm<16_384>;
            let mut alloc_table = || unsafe { (*pmm_ptr).alloc_frame() };
            let mut free_table = |frame| unsafe {
                (*pmm_ptr)
                    .free_frame(frame)
                    .expect("VMM rollback failed to return a page-table frame to PMM");
            };
            let mut p2v = |phys: u64| phys as *mut PageTable;

            clone_kernel_pml4(kernel_pml4, proc_a_pml4, &mut p2v)
                .expect("clone_kernel_pml4 proc A failed");
            clone_kernel_pml4(kernel_pml4, proc_b_pml4, &mut p2v)
                .expect("clone_kernel_pml4 proc B failed");

                        map_4k_with_rollback(
                            proc_a_pml4,
                            PROC_CODE_VA,
                            a_code_phys,
                            PageFlags::USER_ACCESSIBLE,
                            &mut alloc_table,
                            &mut free_table,
                            &mut p2v,
                        )
            .expect("map proc A code failed");
                        map_4k_with_rollback(
                            proc_a_pml4,
                            PROC_STACK_VA,
                            a_stack_phys,
                            PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                            &mut alloc_table,
                            &mut free_table,
                            &mut p2v,
                        )
            .expect("map proc A stack failed");

                        map_4k_with_rollback(
                            proc_b_pml4,
                            PROC_CODE_VA,
                            b_code_phys,
                            PageFlags::USER_ACCESSIBLE,
                            &mut alloc_table,
                            &mut free_table,
                            &mut p2v,
                        )
            .expect("map proc B code failed");
                        map_4k_with_rollback(
                            proc_b_pml4,
                            PROC_STACK_VA,
                            b_stack_phys,
                            PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                            &mut alloc_table,
                            &mut free_table,
                            &mut p2v,
                        )
            .expect("map proc B stack failed");
                        map_4k_with_rollback(
                            proc_b_pml4,
                            PROC_B_SECRET_VA,
                            b_secret_phys,
                            PageFlags::USER_ACCESSIBLE | PageFlags::WRITABLE | PageFlags::NO_EXECUTE,
                            &mut alloc_table,
                            &mut free_table,
                            &mut p2v,
                        )
            .expect("map proc B secret failed");

            assert_eq!(translate(proc_a_pml4, PROC_B_SECRET_VA, &mut p2v), None);
            assert_eq!(
                translate(proc_b_pml4, PROC_B_SECRET_VA, &mut p2v),
                Some(b_secret_phys)
            );
            (proc_a_pml4, proc_b_pml4, b_code_phys, b_secret_phys)
        };

        assert_ne!(proc_a_pml4, kernel_pml4);
        assert_ne!(proc_b_pml4, kernel_pml4);
        assert_ne!(proc_a_pml4, proc_b_pml4);

        // Process B reads its own private page under CR3_B and exits cleanly via SYS_EXIT (nr = 4).
        fb::checkpoint(15, "08b PROC B");
        write_cr3(proc_b_pml4);
        let res_b =
            ring3_test::run_ring3_read_probe(PROC_CODE_VA, PROC_STACK_VA + PAGE_SIZE, 0, 0, 0);
        write_cr3(kernel_pml4);
        assert!(!res_b.pf_caught, "Process B unexpectedly faulted");
        assert_eq!(res_b.reported, PROC_B_MAGIC, "Process B read wrong secret");

        // Process A attempts to read Process B's private VA under CR3_A -> must #PF (err = 0x4).
        fb::checkpoint(16, "08c PROC A");
        write_cr3(proc_a_pml4);
        let res_a = ring3_test::run_ring3_read_probe(
            PROC_CODE_VA,
            PROC_STACK_VA + PAGE_SIZE,
            PROC_B_SECRET_VA,
            0x7,
            0x4,
        );
        write_cr3(kernel_pml4);
        assert!(
            res_a.pf_caught,
            "Process A cross-process read did not fault"
        );
        assert_eq!(
            res_a.pf_err & 0x7,
            0x4,
            "Process A #PF expected user not-present read (0x4)"
        );

        let b_intact = core::ptr::read_volatile(b_secret_phys as *const u64) == PROC_B_MAGIC;
        assert!(b_intact, "Process B secret corrupted after Process A fault");

        let _ = writeln!(
            serial::SerialPort,
            "PROC_ISO: cr3_a=0x{:x} cr3_b=0x{:x} b_read=ok a_read_b=denied pf_vec=14 pf_err=0x{:x} b_intact={} ok",
            proc_a_pml4,
            proc_b_pml4,
            res_a.pf_err,
            b_intact
        );

        // Stage 6 PR 4: dynamic Ring 3 IRQ preemption proof (RFLAGS = 0x202, IF = 1).
        // Reuses Process B's user code page and stack under CR3_B to prove swapgs + 16-byte
        // aligned LAPIC timer (0x41) entry/exit directly from CPL=3 before SYS_EXIT (nr = 4).
        core::ptr::write_bytes(b_code_phys as *mut u8, 0, PAGE_SIZE as usize);
        let irq_code = slice::from_raw_parts_mut(b_code_phys as *mut u8, PAGE_SIZE as usize);
        ring3_test::write_user_irq_wait_stub(irq_code);
        write_cr3(proc_b_pml4);
        let from_cpl3 = ring3_test::run_ring3_irq_probe(PROC_CODE_VA, PROC_STACK_VA + PAGE_SIZE);
        write_cr3(kernel_pml4);
        assert!(
            from_cpl3 >= 1,
            "LAPIC timer (0x41) never preempted Ring 3 (IF = 1)"
        );
        let _ = writeln!(
            serial::SerialPort,
            "RING3_IRQ: from_cpl3={} exit_clean=true ok",
            from_cpl3
        );
    }

    #[cfg(feature = "test-panic")]
    {
        panic!("RG-01 deliberate panic test");
    }

    #[cfg(not(feature = "test-panic"))]
    {
        #[cfg(feature = "pe-loader-test")]
        {
            // Stage 8b-3: kernel-owned, test-only synthetic PE32+ loader, transactional rollback
            // matrix, PTE/byte verification, RO/NX hardware #PF probes, and Ring 3 exit via RAX=4.
            pe_loader_test::run_pe_loader_self_test();
        }

        #[cfg(feature = "desktop")]
        {
            unsafe {
                fb::checkpoint(18, "09 KBD IRQ1");
                arch_x86::enable_keyboard_irq();
            }
            let _ = arch_x86::pop_scancode();
            let _ = writeln!(
                serial::SerialPort,
                "KBD: irq1=0x{:x} port=0x60 ready=true ok",
                arch_x86::KEYBOARD_VECTOR
            );
            fb::checkpoint(19, "10 DESKTOP");
            let ok = fb::paint_desktop_shell();
            let _ = writeln!(
                serial::SerialPort,
                "DESKTOP: compositor=ok shell={} palette=aurora_v06 ok",
                if ok { "ok" } else { "skip" }
            );
        }
        #[cfg(not(feature = "desktop"))]
        {
            fb::checkpoint(18, "09 MINIMAL OK");
            let _ = fb::paint_boot_banner();
        }
        serial::print_line("ZERO_BOOT_OK");
        #[cfg(feature = "qemu-debug-exit")]
        qemu_exit(0x10); // exit code 33
        #[cfg(all(feature = "desktop", not(feature = "qemu-debug-exit")))]
        {
            let mut oobe = zero_shell::oobe::OobeState::new();
            let mut decoder = zero_shell::input::Set1Decoder::new();
            serial::print_line("OOBE: ready");
            let _ = fb::paint_oobe_panel(&oobe);
            // SAFETY: The keyboard IDT/PIC handler is installed before the live OOBE loop.
            unsafe {
                core::arch::asm!("sti", options(nomem, nostack));
            }
            loop {
                // SAFETY: The IDT is active; disabling interrupts protects the empty-check/HLT
                // transition from a lost keyboard wakeup.
                unsafe {
                    core::arch::asm!("cli", options(nomem, nostack));
                }
                let scancode = arch_x86::pop_scancode();
                if scancode.is_none() {
                    // SAFETY: STI's interrupt shadow guarantees the following HLT observes a
                    // keyboard IRQ that arrives after the queue check.
                    unsafe {
                        core::arch::asm!("sti", "hlt", options(nomem, nostack));
                    }
                    continue;
                }
                // SAFETY: The keyboard handler and IDT are initialized before this loop.
                unsafe {
                    core::arch::asm!("sti", options(nomem, nostack));
                }
                if let Some(sc) = scancode {
                    if let Some(key) = decoder.push_byte(sc) {
                        use zero_shell::oobe::OobeTransition;
                        let transition = match key {
                            zero_shell::input::ShellKey::ArrowRight => {
                                if oobe.advance() {
                                    OobeTransition::StepChanged { step: oobe.step }
                                } else {
                                    OobeTransition::NoOp
                                }
                            }
                            zero_shell::input::ShellKey::ArrowLeft => {
                                if oobe.back() {
                                    OobeTransition::StepChanged { step: oobe.step }
                                } else {
                                    OobeTransition::NoOp
                                }
                            }
                            _ => key
                                .to_oobe_key()
                                .map_or(OobeTransition::NoOp, |key| oobe.handle_key(key)),
                        };
                        if transition != OobeTransition::NoOp {
                            let _ = fb::paint_oobe_panel(&oobe);
                        }
                        if matches!(
                            transition,
                            OobeTransition::Completed | OobeTransition::Cancelled
                        ) {
                            if transition == OobeTransition::Completed {
                                let _ = writeln!(
                                    serial::SerialPort,
                                    "OOBE: completed profile_len={}",
                                    oobe.config.profile_name_len
                                );
                            } else {
                                serial::print_line("OOBE: cancelled");
                            }
                            run_desktop_shell(decoder, oobe.config.appearance);
                        }
                    }
                }
            }
        }
        #[cfg(not(all(feature = "desktop", not(feature = "qemu-debug-exit"))))]
        halt_loop();
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    fb::paint_panic_info(info);
    serial::print_line("ZERO_KERNEL_PANIC");
    let _ = writeln!(serial::SerialPort, "PANIC: {info}");
    #[cfg(feature = "qemu-debug-exit")]
    qemu_exit(0x11); // exit code 35
    halt_loop();
}
