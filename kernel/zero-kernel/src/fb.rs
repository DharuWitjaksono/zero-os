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
const COLOR_PANIC_BODY_BG: u32 = 0x000F_172A;
const COLOR_PANIC_TEXT: u32 = 0x00F8_FAFC;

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

#[cfg(all(not(feature = "test-panic"), feature = "desktop"))]
const fn default_shell_theme() -> zero_shell::ShellTheme {
    zero_shell::ShellTheme {
        desktop_bg: zero_compositor::Color(0x00F4_EFEA),
        strip_bg: zero_compositor::Color(0x00E8_E0D6),
        ws_inactive: zero_compositor::Color(0x00DD_D3C7),
        ws_active: zero_compositor::Color(0x00B8_5A3A),
        ws_selected: zero_compositor::Color(0x005E_7A65),
        ws_focus_ring: zero_compositor::Color(0x002B_211A),
        anchor_bg: zero_compositor::Color(0x00FA_F7F3),
        anchor_border: zero_compositor::Color(0x009E_8F80),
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
    let theme = default_shell_theme();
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

/// Redraw only the centered OOBE progress panel when keyboard input updates `OobeState`.
#[cfg(all(
    not(feature = "test-panic"),
    feature = "desktop",
    not(feature = "qemu-debug-exit")
))]
pub fn paint_oobe_panel(oobe: &zero_shell::oobe::OobeState) -> bool {
    if !FB_READY.load(Ordering::Acquire) {
        return false;
    }
    // SAFETY: `FB_INFO` is immutable after `init()` sets `FB_READY`.
    let info = unsafe { FB_INFO };
    let theme = default_shell_theme();
    let mut sink = FbPixelSink {
        width: info.width,
        height: info.height,
    };
    zero_shell::oobe::render_oobe_panel(oobe, &theme, &mut sink);
    true
}

fn draw_char(x0: u32, y0: u32, ch: u8, scale: u32, color: u32) {
    let rows = crate::fb_font::glyph(ch);
    for (row_idx, bits) in rows.iter().enumerate() {
        for col_idx in 0..crate::fb_font::GLYPH_W {
            if (bits & (1 << (crate::fb_font::GLYPH_W - 1 - col_idx))) != 0 {
                fill_rect(
                    x0.saturating_add(col_idx * scale),
                    y0.saturating_add((row_idx as u32) * scale),
                    scale,
                    scale,
                    color,
                );
            }
        }
    }
}

struct PanicFbWriter {
    x: u32,
    y: u32,
    margin_x: u32,
    max_x: u32,
    max_y: u32,
    scale: u32,
    color: u32,
}

impl PanicFbWriter {
    fn newline(&mut self) {
        self.x = self.margin_x;
        self.y = self
            .y
            .saturating_add((crate::fb_font::GLYPH_H + 3) * self.scale);
    }
}

impl core::fmt::Write for PanicFbWriter {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let step_x = (crate::fb_font::GLYPH_W + 1) * self.scale;
        for b in s.bytes() {
            if b == b'\n' {
                self.newline();
                continue;
            }
            if b == b'\r' {
                continue;
            }
            if self.x.saturating_add(step_x) > self.max_x {
                self.newline();
            }
            if self.y.saturating_add(crate::fb_font::GLYPH_H * self.scale) > self.max_y {
                break;
            }
            draw_char(self.x, self.y, b, self.scale, self.color);
            self.x = self.x.saturating_add(step_x);
        }
        Ok(())
    }
}

/// Append-only bare-metal GOP breadcrumb line (zero alloc, no formatting, never clears full screen).
pub fn checkpoint(step: u32, label: &str) {
    if !FB_READY.load(Ordering::Acquire) {
        return;
    }
    let fb_info = unsafe { FB_INFO };
    let y = 8u32.saturating_add(step.saturating_mul(18));
    if y.saturating_add(16) > fb_info.height {
        return;
    }
    let strip_w = fb_info.width.min(360);
    fill_rect(0, y, strip_w, 16, COLOR_PANIC_BODY_BG);
    let mut x = 8u32;
    let step_x = (crate::fb_font::GLYPH_W + 1) * 2;
    let max_x = strip_w.saturating_sub(8);
    for b in label.bytes() {
        if x.saturating_add(step_x) > max_x {
            break;
        }
        draw_char(x, y + 1, b, 2, COLOR_PANIC_TEXT);
        x = x.saturating_add(step_x);
    }
}

/// Paint the crimson panic banner first, clear only the text band (`y = 64..360`), and render `PanicInfo`.
pub fn paint_panic_info(info: &core::panic::PanicInfo<'_>) {
    use core::fmt::Write;
    if !FB_READY.load(Ordering::Acquire) {
        return;
    }
    let fb_info = unsafe { FB_INFO };
    let bar_h = fb_info.height.min(64);
    fill_rect(0, 0, fb_info.width, bar_h, COLOR_PANIC_BG);
    fill_rect(
        0,
        bar_h.saturating_sub(4),
        fb_info.width,
        4,
        COLOR_PANIC_BAR,
    );

    let mut header = PanicFbWriter {
        x: 20,
        y: 18,
        margin_x: 20,
        max_x: fb_info.width.saturating_sub(20),
        max_y: bar_h.saturating_sub(4),
        scale: 3,
        color: COLOR_PANIC_TEXT,
    };
    let _ = writeln!(header, "KERNEL PANIC");

    let body_h = fb_info.height.saturating_sub(bar_h).min(296);
    if body_h > 0 {
        fill_rect(0, bar_h, fb_info.width, body_h, COLOR_PANIC_BODY_BG);
    }

    let mut body = PanicFbWriter {
        x: 20,
        y: bar_h.saturating_add(20),
        margin_x: 20,
        max_x: fb_info.width.saturating_sub(20),
        max_y: bar_h.saturating_add(body_h).saturating_sub(12),
        scale: 2,
        color: COLOR_PANIC_TEXT,
    };
    if let Some(loc) = info.location() {
        let _ = writeln!(body, "at {}:{}:{}", loc.file(), loc.line(), loc.column());
    }
    let _ = writeln!(body);
    let _ = writeln!(body, "{}", info.message());
}

#[derive(Clone, Copy)]
pub struct GpDiag {
    pub cr3: u64,
    pub gdtr_base: u64,
    pub gdtr_limit: u16,
    pub gdt5: Option<u64>,
    pub gdt6: Option<u64>,
    pub fault_rsp: u64,
    pub iret_frame: Option<[u64; 5]>,
}

/// Paint a high-contrast exception screen (`vector`, `err`, optional `cr2`, `rip`, and `#GP` diag) on bare-metal GOP.
pub fn paint_exception(
    vector: u64,
    err_code: u64,
    cr2: Option<u64>,
    rip: u64,
    gp: Option<&GpDiag>,
) {
    use core::fmt::Write;
    if !FB_READY.load(Ordering::Acquire) {
        return;
    }
    let fb_info = unsafe { FB_INFO };
    let bar_h = fb_info.height.min(64);
    fill_rect(0, 0, fb_info.width, bar_h, COLOR_PANIC_BG);
    fill_rect(
        0,
        bar_h.saturating_sub(4),
        fb_info.width,
        4,
        COLOR_PANIC_BAR,
    );

    let mut header = PanicFbWriter {
        x: 20,
        y: 18,
        margin_x: 20,
        max_x: fb_info.width.saturating_sub(20),
        max_y: bar_h.saturating_sub(4),
        scale: 3,
        color: COLOR_PANIC_TEXT,
    };
    let _ = writeln!(header, "CPU EXCEPTION");

    let body_h = fb_info.height.saturating_sub(bar_h).min(220);
    if body_h > 0 {
        fill_rect(0, bar_h, fb_info.width, body_h, COLOR_PANIC_BODY_BG);
    }

    let mut body = PanicFbWriter {
        x: 20,
        y: bar_h.saturating_add(16),
        margin_x: 20,
        max_x: fb_info.width.saturating_sub(20),
        max_y: bar_h.saturating_add(body_h).saturating_sub(8),
        scale: 2,
        color: COLOR_PANIC_TEXT,
    };
    let _ = writeln!(
        body,
        "vector={} err=0x{:x} rip=0x{:x}",
        vector, err_code, rip
    );
    if let Some(addr) = cr2 {
        let _ = writeln!(body, "cr2=0x{:x}", addr);
    }
    if let Some(d) = gp {
        let _ = writeln!(body, "cr3=0x{:x} frsp=0x{:x}", d.cr3, d.fault_rsp);
        let _ = writeln!(
            body,
            "sgdt base=0x{:x} lim=0x{:x}",
            d.gdtr_base, d.gdtr_limit
        );
        match (d.gdt5, d.gdt6) {
            (Some(g5), Some(g6)) => {
                let _ = writeln!(body, "gdt5=0x{:016x} gdt6=0x{:016x}", g5, g6);
            }
            _ => {
                let _ = writeln!(body, "gdt5/6=UNREADABLE");
            }
        }
        if let Some([irip, ics, irfl, irsp, iss]) = d.iret_frame {
            let _ = writeln!(body, "irip=0x{:x} ics=0x{:x}", irip, ics);
            let _ = writeln!(body, "irfl=0x{:x} irsp=0x{:x} iss=0x{:x}", irfl, irsp, iss);
        } else {
            let _ = writeln!(body, "iret_frame=UNREADABLE");
        }
    }
}
