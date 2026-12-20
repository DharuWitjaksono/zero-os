use boot_info::FramebufferInfo;
use core::ptr::write_volatile;
use core::sync::atomic::{AtomicBool, Ordering};

static FB_READY: AtomicBool = AtomicBool::new(false);
static mut FB_INFO: FramebufferInfo = FramebufferInfo::empty();

#[cfg(not(feature = "test-panic"))]
const COLOR_BOOT_BG: u32 = 0x001E_3A5F;
#[cfg(not(feature = "test-panic"))]
const COLOR_BOOT_OK: u32 = 0x0016_A34A;
const COLOR_PANIC_BG: u32 = 0x0099_1B1B;
const COLOR_PANIC_BAR: u32 = 0x00FE_CACA;

/// Register the identity-mapped GOP linear framebuffer from `BootInfo`.
/// Only 4-byte BGRX/RGBX pixel formats within non-zero bounds are enabled.
pub fn init(info: &FramebufferInfo) -> bool {
    if info.addr == 0
        || info.size == 0
        || info.width == 0
        || info.height == 0
        || info.stride < info.width
        || info.bytes_per_pixel != 4
    {
        return false;
    }
    // SAFETY: Called once on BSP before enabling panic fallback rendering; framebuffer lies
    // inside the kernel's 4 GiB identity map.
    unsafe {
        FB_INFO = *info;
    }
    FB_READY.store(true, Ordering::Release);
    true
}

/// Fill a clipped rectangle in the GOP framebuffer using volatile 32-bit MMIO writes.
pub fn fill_rect(x0: u32, y0: u32, w: u32, h: u32, color: u32) {
    if !FB_READY.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: `FB_INFO` is immutable after `init()` sets `FB_READY`.
    let info = unsafe { FB_INFO };
    let x_end = x0.saturating_add(w).min(info.width);
    let y_end = y0.saturating_add(h).min(info.height);
    let base = info.addr as usize;
    let max_bytes = info.size as usize;

    let mut y = y0;
    while y < y_end {
        let row_off = (y as usize).saturating_mul(info.stride as usize);
        let mut x = x0;
        while x < x_end {
            let byte_off = row_off.saturating_add(x as usize).saturating_mul(4);
            if let (Some(end), Some(pixel_addr)) =
                (byte_off.checked_add(4), base.checked_add(byte_off))
            {
                if end <= max_bytes {
                    // SAFETY: Bounds checked against `info.size`; volatile write avoids creating
                    // Rust `&mut` references to video MMIO memory.
                    unsafe {
                        write_volatile(pixel_addr as *mut u32, color);
                    }
                }
            }
            x += 1;
        }
        y += 1;
    }
}

/// Paint a compact top status banner confirming kernel boot reached `ZERO_BOOT_OK`.
#[cfg(not(feature = "test-panic"))]
pub fn paint_boot_banner() -> bool {
    if !FB_READY.load(Ordering::Acquire) {
        return false;
    }
    let info = unsafe { FB_INFO };
    let bar_h = info.height.min(28);
    fill_rect(0, 0, info.width, bar_h, COLOR_BOOT_BG);
    fill_rect(8, 6, 16, bar_h.saturating_sub(12), COLOR_BOOT_OK);
    true
}

/// Paint a high-contrast crimson panic banner so bare-metal panics are visible without serial.
pub fn paint_panic_banner() {
    if !FB_READY.load(Ordering::Acquire) {
        return;
    }
    let info = unsafe { FB_INFO };
    let bar_h = info.height.min(64);
    fill_rect(0, 0, info.width, bar_h, COLOR_PANIC_BG);
    fill_rect(0, bar_h.saturating_sub(4), info.width, 4, COLOR_PANIC_BAR);
}
