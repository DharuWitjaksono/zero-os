use boot_info::{FramebufferInfo, PixelFormat};
use core::ptr::write_volatile;
use core::sync::atomic::{AtomicBool, Ordering};

static FB_READY: AtomicBool = AtomicBool::new(false);
static mut FB_INFO: FramebufferInfo = FramebufferInfo::empty();

#[cfg(all(not(feature = "test-panic"), not(feature = "desktop")))]
const COLOR_BOOT_BG: u32 = 0x001E_3A5F;
#[cfg(all(not(feature = "test-panic"), not(feature = "desktop")))]
const COLOR_BOOT_OK: u32 = 0x0016_A34A;
const COLOR_PANIC_BG: u32 = 0x0099_1B1B;
const COLOR_PANIC_BAR: u32 = 0x00FE_CACA;

/// Encode a `0x00RRGGBB` pixel into the framebuffer's native little-endian layout.
#[inline]
const fn encode_pixel(color: u32, fmt: PixelFormat) -> u32 {
    match fmt {
        PixelFormat::Bgrx => color & 0x00FF_FFFF,
        PixelFormat::Rgbx => {
            ((color & 0x0000_00FF) << 16) | (color & 0x0000_FF00) | ((color & 0x00FF_0000) >> 16)
        }
        PixelFormat::Unknown => color & 0x00FF_FFFF,
    }
}

/// Register the identity-mapped GOP linear framebuffer from `BootInfo`.
/// Only 4-byte BGRX/RGBX pixel formats within non-zero bounds are enabled.
pub fn init(info: &FramebufferInfo) -> bool {
    if info.addr == 0
        || info.size == 0
        || info.width == 0
        || info.height == 0
        || info.stride < info.width
        || info.bytes_per_pixel != 4
        || info.pixel_format == PixelFormat::Unknown
    {
        return false;
    }
    // SAFETY: Called once on BSP before enabling panic/desktop rendering; framebuffer lies
    // inside the kernel's 4 GiB identity map.
    unsafe {
        FB_INFO = *info;
    }
    FB_READY.store(true, Ordering::Release);
    true
}

/// Fill a clipped rectangle in the GOP framebuffer using volatile 32-bit MMIO writes.
/// `color` is always passed as `0x00RRGGBB` and swizzled if the GOP mode is `RGBX`.
pub fn fill_rect(x0: u32, y0: u32, w: u32, h: u32, color: u32) {
    if !FB_READY.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: `FB_INFO` is immutable after `init()` sets `FB_READY`.
    let info = unsafe { FB_INFO };
    let encoded = encode_pixel(color, info.pixel_format);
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
                        write_volatile(pixel_addr as *mut u32, encoded);
                    }
                }
            }
            x += 1;
        }
        y += 1;
    }
}

/// Paint a compact top status banner confirming kernel boot reached `ZERO_BOOT_OK`.
#[cfg(all(not(feature = "test-panic"), not(feature = "desktop")))]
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

/// `zero_compositor::PixelSink` adapter targeting the bounds-checked volatile GOP framebuffer.
#[cfg(all(not(feature = "test-panic"), feature = "desktop"))]
pub struct FbPixelSink {
    width: u32,
    height: u32,
}

#[cfg(all(not(feature = "test-panic"), feature = "desktop"))]
impl zero_compositor::PixelSink for FbPixelSink {
    fn width(&self) -> u32 {
        self.width
    }

    fn height(&self) -> u32 {
        self.height
    }

    fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
        fill_rect(x, y, w, h, color);
    }
}

/// Render the initial AURORA v1.3 desktop shell (B1 Flat Top Workspace Strip, Warm Neutral /
/// Terracotta / Sage provisional tokens from `DESIGN.md`) via `zero-compositor` + `zero-shell`.
#[cfg(all(not(feature = "test-panic"), feature = "desktop"))]
pub fn paint_desktop_shell() -> bool {
    if !FB_READY.load(Ordering::Acquire) {
        return false;
    }
    // SAFETY: `FB_INFO` is immutable after `init()` sets `FB_READY`.
    let info = unsafe { FB_INFO };
    let theme = zero_shell::ShellTheme {
        desktop_bg: zero_compositor::Color(0x00F4_EFEA),
        strip_bg: zero_compositor::Color(0x00E8_E0D6),
        ws_inactive: zero_compositor::Color(0x00DD_D3C7),
        ws_active: zero_compositor::Color(0x00B8_5A3A),
        ws_selected: zero_compositor::Color(0x005E_7A65),
        ws_focus_ring: zero_compositor::Color(0x002B_211A),
        anchor_bg: zero_compositor::Color(0x00FA_F7F3),
        anchor_border: zero_compositor::Color(0x009E_8F80),
    };
    let mut state = zero_shell::ShellState::new(3);
    state.activate_focused();
    let mut sink = FbPixelSink {
        width: info.width,
        height: info.height,
    };
    zero_shell::render_shell(&state, &theme, &mut sink);
    let oobe = zero_shell::oobe::OobeState::new();
    zero_shell::oobe::render_oobe_panel(&oobe, &theme, &mut sink);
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
