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
const fn shell_theme(appearance: zero_shell::oobe::AppearanceMode) -> zero_shell::ShellTheme {
    match appearance {
        zero_shell::oobe::AppearanceMode::Light => zero_shell::ShellTheme::aurora_light(),
        zero_shell::oobe::AppearanceMode::Dark => zero_shell::ShellTheme::aurora_dark(),
        zero_shell::oobe::AppearanceMode::HighContrast => zero_shell::ShellTheme::high_contrast(),
    }
}

/// Render the initial AURORA v0.5 desktop shell via `zero-compositor` + `zero-shell`.
#[cfg(all(not(feature = "test-panic"), feature = "desktop"))]
pub fn paint_desktop_shell() -> bool {
    let mut state = zero_shell::ShellState::new(3);
    state.activate_focused();
    paint_shell(&state, zero_shell::oobe::AppearanceMode::Light)
}

#[cfg(all(not(feature = "test-panic"), feature = "desktop"))]
pub fn paint_shell(
    state: &zero_shell::ShellState,
    appearance: zero_shell::oobe::AppearanceMode,
) -> bool {
    if !FB_READY.load(Ordering::Acquire) {
        return false;
    }
    // SAFETY: `FB_INFO` is immutable after `init()` sets `FB_READY`.
    let info = unsafe { FB_INFO };
    let theme = shell_theme(appearance);
    let mut sink = FbPixelSink {
        width: info.width,
        height: info.height,
    };
    zero_shell::render_shell(state, &theme, &mut sink);
    true
}

/// Redraw the centered OOBE panel and its live keyboard-editable profile field.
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
    let theme = shell_theme(oobe.config.appearance);
    let mut sink = FbPixelSink {
        width: info.width,
        height: info.height,
    };
    zero_shell::oobe::render_oobe_panel(oobe, &theme, &mut sink);
    let title = match oobe.step {
        zero_shell::oobe::OobeStep::WelcomeAppearance => b"WELCOME / APPEARANCE".as_slice(),
        zero_shell::oobe::OobeStep::DisplayScaling => b"DISPLAY / SCALING".as_slice(),
        zero_shell::oobe::OobeStep::InputAccessibility => b"INPUT / ACCESSIBILITY".as_slice(),
        zero_shell::oobe::OobeStep::LocalProfileNetwork => b"LOCAL PROFILE".as_slice(),
    };
    let card_w = info.width.saturating_sub(48).min(560);
    let card_h = info
        .height
        .saturating_sub(zero_shell::TOP_STRIP_HEIGHT_PX + 48)
        .min(320);
    let x = info.width.saturating_sub(card_w) / 2 + 24;
    let y = zero_shell::TOP_STRIP_HEIGHT_PX
        + info
            .height
            .saturating_sub(zero_shell::TOP_STRIP_HEIGHT_PX)
            .saturating_sub(card_h)
            / 2
        + 52;
    draw_text(x, y, title, theme.ws_focus_ring.as_u32());
    let ink = theme.ws_focus_ring.as_u32();
    let accent = theme.ws_active.as_u32();
    match oobe.step {
        zero_shell::oobe::OobeStep::WelcomeAppearance => {
            draw_oobe_option(x, y + 28, oobe.focus_index == 0, b"LOCALE:", ink);
            draw_text(
                x + 96,
                y + 28,
                match oobe.config.locale {
                    zero_shell::oobe::Locale::EnUs => b"EN-US".as_slice(),
                    zero_shell::oobe::Locale::IdId => b"ID-ID".as_slice(),
                },
                accent,
            );
            draw_oobe_option(x, y + 48, oobe.focus_index == 1, b"APPEARANCE:", ink);
            draw_text(
                x + 96,
                y + 48,
                match oobe.config.appearance {
                    zero_shell::oobe::AppearanceMode::Light => b"LIGHT".as_slice(),
                    zero_shell::oobe::AppearanceMode::Dark => b"DARK".as_slice(),
                    zero_shell::oobe::AppearanceMode::HighContrast => b"HIGH CONTRAST".as_slice(),
                },
                accent,
            );
            draw_oobe_option(x, y + 68, oobe.focus_index == 2, b"REDUCED MOTION:", ink);
            draw_text(
                x + 144,
                y + 68,
                if oobe.config.reduced_motion {
                    b"ON"
                } else {
                    b"OFF"
                },
                accent,
            );
            draw_text(x, y + 100, b"UP/DOWN CHANGE / TAB FOCUS / ENTER NEXT", ink);
        }
        zero_shell::oobe::OobeStep::DisplayScaling => {
            draw_oobe_option(x, y + 28, oobe.focus_index == 0, b"DISPLAY SCALE:", ink);
            draw_text(
                x + 144,
                y + 28,
                match oobe.config.scale {
                    zero_shell::oobe::DisplayScale::Scale100 => b"100%".as_slice(),
                    zero_shell::oobe::DisplayScale::Scale150 => b"150%".as_slice(),
                },
                accent,
            );
            draw_oobe_option(x, y + 48, oobe.focus_index == 1, b"ORIENTATION:", ink);
            draw_text(
                x + 144,
                y + 48,
                match oobe.config.orientation {
                    zero_shell::oobe::DisplayOrientation::Landscape => b"LANDSCAPE".as_slice(),
                    zero_shell::oobe::DisplayOrientation::Portrait => b"PORTRAIT".as_slice(),
                },
                accent,
            );
            draw_oobe_option(x, y + 68, oobe.focus_index == 2, b"ANCHOR CLAMP:", ink);
            draw_text(
                x + 144,
                y + 68,
                if oobe.config.context_anchor_clamped {
                    b"ON"
                } else {
                    b"OFF"
                },
                accent,
            );
            draw_text(x, y + 100, b"UP/DOWN CHANGE / TAB FOCUS / ENTER NEXT", ink);
        }
        zero_shell::oobe::OobeStep::InputAccessibility => {
            draw_oobe_option(x, y + 28, oobe.focus_index == 0, b"KEYBOARD:", ink);
            draw_text(
                x + 112,
                y + 28,
                match oobe.config.keyboard_layout {
                    zero_shell::oobe::KeyboardLayout::Us => b"US".as_slice(),
                    zero_shell::oobe::KeyboardLayout::Id => b"ID".as_slice(),
                },
                accent,
            );
            draw_oobe_option(x, y + 48, oobe.focus_index == 1, b"TOUCH:", ink);
            draw_text(
                x + 112,
                y + 48,
                if oobe.config.long_press_ms == 300 {
                    b"300MS / 8PX"
                } else {
                    b"500MS / 16PX"
                },
                accent,
            );
            draw_oobe_option(x, y + 68, oobe.focus_index == 2, b"SCREEN READER:", ink);
            draw_text(
                x + 144,
                y + 68,
                if oobe.config.screen_reader_announcements {
                    b"ON"
                } else {
                    b"OFF"
                },
                accent,
            );
            draw_text(x, y + 100, b"UP/DOWN CHANGE / TAB FOCUS / ENTER NEXT", ink);
        }
        zero_shell::oobe::OobeStep::LocalProfileNetwork => {
            draw_oobe_option(x, y + 28, oobe.focus_index == 0, b"PROFILE:", ink);
            draw_text(x + 96, y + 28, oobe.config.profile_name_bytes(), accent);
            draw_oobe_option(
                x,
                y + 48,
                oobe.focus_index == 1,
                b"NETWORK: NOT CHECKED (LOCAL OK)",
                ink,
            );
            draw_oobe_option(x, y + 68, oobe.focus_index == 2, b"LAUNCH WORKSPACE", ink);
            draw_text(
                x,
                y + 100,
                b"TYPE NAME / BACKSPACE / TAB / ENTER TO LAUNCH",
                ink,
            );
        }
    }
    true
}

#[cfg(all(
    not(feature = "test-panic"),
    feature = "desktop",
    not(feature = "qemu-debug-exit")
))]
fn draw_oobe_option(x: u32, y: u32, focused: bool, label: &[u8], color: u32) {
    if focused {
        draw_char(x, y, b'>', 1, color);
    }
    draw_text(x.saturating_add(12), y, label, color);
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

#[cfg(all(
    not(feature = "test-panic"),
    feature = "desktop",
    not(feature = "qemu-debug-exit")
))]
fn draw_text(mut x: u32, y: u32, text: &[u8], color: u32) {
    for byte in text {
        draw_char(x, y, *byte, 1, color);
        x = x.saturating_add(crate::fb_font::GLYPH_W + 1);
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
