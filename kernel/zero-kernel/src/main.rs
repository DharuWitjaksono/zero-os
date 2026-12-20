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

// 16_384 * 64 frame * 4 KiB = 4 GiB cakupan RAM fisik (256 KiB total di .bss).
static mut PMM: BitmapPmm<16_384> = BitmapPmm::new();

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

fn init_pmm_and_selftest(boot_info: &BootInfo, boot_info_ptr: *const BootInfo) {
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

    init_pmm_and_selftest(boot_info, boot_info_ptr);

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
