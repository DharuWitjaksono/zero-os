//! Minimal no_std, no-CRT PE32+ Console fixture source for ZERO OS Stage 8c-1.
//!
//! Canonical build host: CI `ubuntu-24.04` (`rustc 1.101.0`, commit `4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25`).
//!
//! Built with:
//! rustc --edition 2021 --crate-type bin --target x86_64-pc-windows-msvc \
//!   -C opt-level=2 -C panic=abort -C linker=<rust-lld.exe> \
//!   -C link-arg=/SUBSYSTEM:CONSOLE -C link-arg=/ENTRY:mainCRTStartup \
//!   -C link-arg=/NODEFAULTLIB -C link-arg=/BASE:0x8000000000 \
//!   -C link-arg=/FIXED:NO -C link-arg=/DYNAMICBASE -C link-arg=/DEBUG:NONE \
//!   -C link-arg=/TIMESTAMP:0 \
//!   crates/zero-pe/fixtures/stage8c_hello.rs -o crates/zero-pe/fixtures/stage8c_hello.exe

#![no_std]
#![no_main]

use core::panic::PanicInfo;

static MSG: &[u8] = b"ZERO-OS 8C-1 HELLO\n";
static MSG_PTR: &u8 = &MSG[0];

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

#[no_mangle]
pub extern "C" fn mainCRTStartup() -> i32 {
    let _p = unsafe { core::ptr::read_volatile(&MSG_PTR) };
    4
}
