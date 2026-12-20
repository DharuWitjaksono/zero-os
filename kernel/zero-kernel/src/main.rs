#![no_std]
#![no_main]

mod serial;

use boot_info::{BootInfo, MemoryRegion};
use core::arch::asm;
use core::fmt::Write;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr::addr_of;
use core::ptr::addr_of_mut;
use core::slice;
use pmm::{BitmapPmm, PAGE_SIZE};
use vmm::{map_2m, translate, PageFlags, PageTable, ADDR_MASK, HUGE_PAGE_2M_SIZE};

// 16_384 * 64 frame * 4 KiB = 4 GiB cakupan RAM fisik (256 KiB total di .bss).
static mut PMM: BitmapPmm<16_384> = BitmapPmm::new();

const HIGHER_HALF_OFFSET: u64 = 0xFFFF_8000_0000_0000;
const DIRECT_MAP_BYTES: u64 = 4 * 1024 * 1024 * 1024; // 4 GiB

extern "C" {
    static __kernel_start: u8;
    static __kernel_end: u8;
}

#[cfg(feature = "qemu-debug-exit")]
fn qemu_exit(code: u8) {
    // isa-debug-exit pada port 0xF4 menghasilkan exit code (code << 1) | 1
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

fn init_memory_and_switch_cr3(boot_info: &BootInfo, boot_info_ptr: *const BootInfo) {
    let regions = unsafe {
        slice::from_raw_parts(
            boot_info.memory_map_addr as *const MemoryRegion,
            boot_info.memory_map_entries as usize,
        )
    };

    let pmm = unsafe { &mut *addr_of_mut!(PMM) };
    pmm.init_from_regions(regions);

    let k_start = addr_of!(__kernel_start) as u64;
    let k_end = addr_of!(__kernel_end) as u64;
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

    // Bangun page table baru: 4 GiB identity map + 4 GiB higher-half direct map
    // memakai halaman besar 2 MiB (tanpa bit NO_EXECUTE agar aman jika EFER.NXE == 0).
    let pml4_phys = pmm
        .alloc_frame()
        .expect("VMM failed to allocate PML4 frame");
    unsafe {
        core::ptr::write_bytes(pml4_phys as *mut u8, 0, PAGE_SIZE as usize);
    }
    let mut table_count = 0usize;
    let mut alloc_table = || -> Option<u64> {
        let frame = pmm.alloc_frame()?;
        table_count += 1;
        Some(frame)
    };
    let mut p2v = |phys: u64| phys as *mut PageTable;

    let mut offset = 0u64;
    while offset < DIRECT_MAP_BYTES {
        unsafe {
            map_2m(
                pml4_phys,
                offset,
                offset,
                PageFlags::WRITABLE,
                &mut alloc_table,
                &mut p2v,
            )
            .expect("VMM identity map_2m failed");
            map_2m(
                pml4_phys,
                HIGHER_HALF_OFFSET + offset,
                offset,
                PageFlags::WRITABLE,
                &mut alloc_table,
                &mut p2v,
            )
            .expect("VMM higher-half map_2m failed");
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

        // Aktifkan CR3 baru lalu verifikasi lewat alias higher-half.
        write_cr3(pml4_phys);
        let active_cr3 = read_cr3() & ADDR_MASK;
        assert_eq!(active_cr3, pml4_phys);

        let id_byte = core::ptr::read_volatile(k_start as *const u8);
        let hh_byte = core::ptr::read_volatile((HIGHER_HALF_OFFSET + k_start) as *const u8);
        assert_eq!(id_byte, hh_byte);

        let _ = writeln!(
            serial::SerialPort,
            "VMM: cr3=0x{:x} id_map=4GiB hh_alias_ok={} tables={} ok",
            active_cr3,
            id_byte == hh_byte,
            table_count
        );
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

    #[cfg(feature = "test-panic")]
    {
        panic!("RG-01 deliberate panic test");
    }

    #[cfg(not(feature = "test-panic"))]
    {
        serial::print_line("ZERO_BOOT_OK");
        #[cfg(feature = "qemu-debug-exit")]
        qemu_exit(0x10); // exit code 33
        halt_loop();
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    serial::print_line("ZERO_KERNEL_PANIC");
    let _ = writeln!(serial::SerialPort, "PANIC: {info}");
    #[cfg(feature = "qemu-debug-exit")]
    qemu_exit(0x11); // exit code 35
    halt_loop();
}
