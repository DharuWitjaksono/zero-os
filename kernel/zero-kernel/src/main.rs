#![no_std]
#![no_main]

mod serial;

use boot_info::BootInfo;
use core::arch::asm;
use core::fmt::Write;
use core::panic::PanicInfo;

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
