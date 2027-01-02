#![no_std]
#![forbid(unsafe_code)]

pub mod acceptance;
pub mod input;
pub mod layout;
pub mod oobe;

use zero_compositor::{Color, PixelSink, Rect};

pub const MAX_WORKSPACES: usize = 8;
/// Provisional minimum logical touch target size from AURORA v1.3 Workspace Overview spec.
pub const TOUCH_TARGET_MIN_PX: u32 = 44;
/// Default height of the B1 Flat Top Workspace Strip (logical px).
pub const TOP_STRIP_HEIGHT_PX: u32 = 48;

/// Theme tokens injected by Visual Lock (`DESIGN.md`) so shell logic stays decoupled from colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellTheme {
    pub desktop_bg: Color,
    pub strip_bg: Color,
    pub ws_inactive: Color,
    pub ws_active: Color,
    pub ws_selected: Color,
    pub ws_focus_ring: Color,
    pub anchor_bg: Color,
    pub anchor_border: Color,
}

impl ShellTheme {
    /// AURORA v0.6 Light palette from `DESIGN.md` Section 2.2.
    pub const fn aurora_light() -> Self {
        Self {
            desktop_bg: Color(0x00F4_F6FA),
            strip_bg: Color(0x00E2_E8F0),
            ws_inactive: Color(0x0052_6075),
            ws_active: Color(0x000F_766E),
            ws_selected: Color(0x001E_293B),
            ws_focus_ring: Color(0x000F_172A),
            anchor_bg: Color(0x00FF_FFFF),
            anchor_border: Color(0x0052_6075),
        }
    }

    pub const fn aurora_dark() -> Self {
        Self {
            desktop_bg: Color(0x000B_0E18),
            strip_bg: Color(0x0018_1E34),
            ws_inactive: Color(0x002A_3452),
            ws_active: Color(0x0058_C4FF),
            ws_selected: Color(0x0021_2A48),
            ws_focus_ring: Color(0x00F0_F5FF),
            anchor_bg: Color(0x0018_1E34),
            anchor_border: Color(0x008C_9ABA),
        }
    }

    pub const fn high_contrast() -> Self {
        Self {
            desktop_bg: Color(0x0000_0000),
            strip_bg: Color(0x0000_0000),
            ws_inactive: Color(0x001A_1A1A),
            ws_active: Color(0x00FF_FF00),
            ws_selected: Color(0x0000_FFFF),
            ws_focus_ring: Color(0x00FF_FFFF),
            anchor_bg: Color(0x0000_0000),
            anchor_border: Color(0x00FF_FFFF),
        }
    }
}

/// Display bounds in global logical coordinates (negative origins are valid for secondary monitors).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayRect {
    pub origin_x: i32,
    pub origin_y: i32,
    pub width: u32,
    pub height: u32,
}

impl DisplayRect {
    pub const fn new(origin_x: i32, origin_y: i32, width: u32, height: u32) -> Self {
        Self {
            origin_x,
            origin_y,
            width,
            height,
        }
    }

    /// Clamp a window/popover rect inside this display's bounds (used on hot-unplug fallback).
    pub fn clamp_rect(&self, rect: Rect) -> Rect {
        let clamped_w = rect.w.min(self.width);
        let clamped_h = rect.h.min(self.height);
        let max_x = self
            .origin_x
            .saturating_add(self.width.saturating_sub(clamped_w) as i32);
        let max_y = self
            .origin_y
            .saturating_add(self.height.saturating_sub(clamped_h) as i32);
        let x = rect.x.max(self.origin_x).min(max_x);
        let y = rect.y.max(self.origin_y).min(max_y);
        Rect::new(x, y, clamped_w, clamped_h)
    }
}

/// AURORA v1.3 global Workspace Overview state (single global workspace across displays).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellState {
    pub workspace_count: usize,
    pub active_ws: usize,
    pub focused_ws: usize,
    pub selected_ws: Option<usize>,
    pub overview_open: bool,
    pub anchor_open: bool,
    pub anchor_display: Option<usize>,
}

impl ShellState {
    pub const fn new(workspace_count: usize) -> Self {
        let count = if workspace_count == 0 {
            1
        } else if workspace_count > MAX_WORKSPACES {
            MAX_WORKSPACES
        } else {
            workspace_count
        };
        Self {
            workspace_count: count,
            active_ws: 0,
            focused_ws: 0,
            selected_ws: None,
            overview_open: false,
            anchor_open: false,
            anchor_display: None,
        }
    }

    /// Move roving keyboard focus across workspace strip items with wrap-around.
    pub fn move_focus(&mut self, delta: isize) {
        let count = self.workspace_count as isize;
        let next = ((self.focused_ws as isize) + delta).rem_euclid(count);
        self.focused_ws = next as usize;
    }

    /// Activate the currently focused workspace (`Enter` / `Space`).
    pub fn activate_focused(&mut self) {
        self.active_ws = self.focused_ws;
        self.selected_ws = Some(self.focused_ws);
    }

    /// Open the Context Anchor popover pinned to `display_idx` (`Shift+F10`).
    pub fn open_context_anchor(&mut self, display_idx: usize) {
        self.anchor_open = true;
        self.anchor_display = Some(display_idx);
    }

    /// Dismiss the topmost transient layer (`Escape`): Context Anchor first, then Overview.
    /// Returns `true` if a layer was closed.
    pub fn close_topmost_layer(&mut self) -> bool {
        if self.anchor_open {
            self.anchor_open = false;
            self.anchor_display = None;
            return true;
        }
        if self.overview_open {
            self.overview_open = false;
            return true;
        }
        false
    }

    /// Compute the bounding rect for workspace chip `idx` in the B1 Flat Top Workspace Strip.
    pub fn workspace_chip_rect(&self, idx: usize) -> Rect {
        let chip_w: u32 = 88;
        let chip_h: u32 = TOUCH_TARGET_MIN_PX;
        let gap: u32 = 8;
        let pad_x: u32 = 12;
        let pad_y: u32 = (TOP_STRIP_HEIGHT_PX.saturating_sub(chip_h)) / 2;
        let x = pad_x.saturating_add((idx as u32).saturating_mul(chip_w + gap));
        Rect::new(x as i32, pad_y as i32, chip_w, chip_h)
    }

    /// Compute a display-clamped Context Anchor popover rect near the focused workspace chip.
    pub fn context_anchor_rect(&self, display: DisplayRect) -> Rect {
        let chip = self.workspace_chip_rect(self.focused_ws);
        let raw = Rect::new(
            display.origin_x.saturating_add(chip.x),
            display
                .origin_y
                .saturating_add(TOP_STRIP_HEIGHT_PX as i32 + 4),
            180,
            96,
        );
        display.clamp_rect(raw)
    }
}

/// Render the B1 Flat Top Workspace Strip, distinct active/selected/focused chip states,
/// and optional Context Anchor popover into `sink`.
pub fn render_shell(state: &ShellState, theme: &ShellTheme, sink: &mut impl PixelSink) {
    let w = sink.width();
    let h = sink.height();
    if w == 0 || h == 0 {
        return;
    }

    // Desktop background & flat top workspace strip.
    sink.fill_rect(0, 0, w, h, theme.desktop_bg.as_u32());
    let strip_h = TOP_STRIP_HEIGHT_PX.min(h);
    sink.fill_rect(0, 0, w, strip_h, theme.strip_bg.as_u32());

    for idx in 0..state.workspace_count {
        let chip = state.workspace_chip_rect(idx);
        let fill = if idx == state.active_ws {
            theme.ws_active
        } else if state.selected_ws == Some(idx) {
            theme.ws_selected
        } else {
            theme.ws_inactive
        };
        if let Some((cx, cy, cw, ch)) = chip.clip_to_viewport(w, strip_h) {
            if idx == state.focused_ws {
                // Distinct 2 px outer focus indicator for roving keyboard focus.
                sink.fill_rect(cx, cy, cw, ch, theme.ws_focus_ring.as_u32());
                if cw > 4 && ch > 4 {
                    sink.fill_rect(cx + 2, cy + 2, cw - 4, ch - 4, fill.as_u32());
                }
            } else {
                sink.fill_rect(cx, cy, cw, ch, fill.as_u32());
            }
        }
    }

    if state.anchor_open {
        let local_display = DisplayRect::new(0, 0, w, h);
        let anchor = state.context_anchor_rect(local_display);
        if let Some((ax, ay, aw, ah)) = anchor.clip_to_viewport(w, h) {
            sink.fill_rect(ax, ay, aw, ah, theme.anchor_border.as_u32());
            if aw > 4 && ah > 4 {
                sink.fill_rect(ax + 2, ay + 2, aw - 4, ah - 4, theme.anchor_bg.as_u32());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestSink {
        w: u32,
        h: u32,
        count: usize,
    }

    impl PixelSink for TestSink {
        fn width(&self) -> u32 {
            self.w
        }
        fn height(&self) -> u32 {
            self.h
        }
        fn fill_rect(&mut self, _x: u32, _y: u32, _w: u32, _h: u32, _color: u32) {
            self.count += 1;
        }
    }

    fn test_theme() -> ShellTheme {
        ShellTheme::aurora_light()
    }

    #[test]
    fn aurora_light_tokens_match_design_lock() {
        let theme = ShellTheme::aurora_light();
        assert_eq!(theme.desktop_bg, Color(0x00F4_F6FA));
        assert_eq!(theme.strip_bg, Color(0x00E2_E8F0));
        assert_eq!(theme.ws_inactive, Color(0x0052_6075));
        assert_eq!(theme.ws_active, Color(0x000F_766E));
        assert_eq!(theme.ws_selected, Color(0x001E_293B));
        assert_eq!(theme.ws_focus_ring, Color(0x000F_172A));
        assert_eq!(theme.anchor_bg, Color(0x00FF_FFFF));
        assert_eq!(theme.anchor_border, Color(0x0052_6075));
        for c in [
            theme.desktop_bg,
            theme.strip_bg,
            theme.ws_inactive,
            theme.ws_active,
            theme.ws_selected,
            theme.ws_focus_ring,
            theme.anchor_bg,
            theme.anchor_border,
        ] {
            assert_eq!(c.as_u32() & 0xFF00_0000, 0);
        }
        assert_ne!(theme.ws_active, theme.ws_selected);
        assert_ne!(theme.ws_active, theme.ws_inactive);
        assert_ne!(theme.ws_selected, theme.ws_inactive);
        assert_ne!(theme.ws_focus_ring, theme.ws_active);
    }

    #[test]
    fn appearance_themes_have_distinct_canvas_and_focus_tokens() {
        let light = ShellTheme::aurora_light();
        let dark = ShellTheme::aurora_dark();
        let high_contrast = ShellTheme::high_contrast();
        assert_ne!(light.desktop_bg, dark.desktop_bg);
        assert_ne!(dark.desktop_bg, high_contrast.desktop_bg);
        assert_ne!(light.ws_focus_ring, dark.ws_focus_ring);
        assert_ne!(dark.ws_focus_ring, high_contrast.ws_focus_ring);
    }

    #[test]
    fn roving_focus_wraps_and_activates() {
        let mut s = ShellState::new(3);
        s.move_focus(-1);
        assert_eq!(s.focused_ws, 2);
        s.activate_focused();
        assert_eq!(s.active_ws, 2);
        assert_eq!(s.selected_ws, Some(2));
        s.move_focus(1);
        assert_eq!(s.focused_ws, 0);
    }

    #[test]
    fn escape_closes_context_anchor_before_overview() {
        let mut s = ShellState::new(4);
        s.overview_open = true;
        s.open_context_anchor(1);
        assert!(s.close_topmost_layer());
        assert!(!s.anchor_open);
        assert!(s.overview_open);
        assert!(s.close_topmost_layer());
        assert!(!s.overview_open);
        assert!(!s.close_topmost_layer());
    }

    #[test]
    fn negative_display_origin_and_hot_unplug_clamp() {
        let primary = DisplayRect::new(0, 0, 1280, 720);
        let secondary_left = DisplayRect::new(-1920, 0, 1920, 1080);
        let on_secondary = Rect::new(-1600, 120, 400, 300);
        let clamped_sec = secondary_left.clamp_rect(on_secondary);
        assert_eq!(clamped_sec, on_secondary);
        // On hot-unplug, clamp cleanly inside primary without moving back automatically.
        let clamped_pri = primary.clamp_rect(clamped_sec);
        assert_eq!(clamped_pri, Rect::new(0, 120, 400, 300));
    }

    #[test]
    fn chip_meets_touch_target_and_renders() {
        let mut s = ShellState::new(3);
        assert!(s.workspace_chip_rect(0).h >= TOUCH_TARGET_MIN_PX);
        let mut sink = TestSink {
            w: 1280,
            h: 720,
            count: 0,
        };
        render_shell(&s, &test_theme(), &mut sink);
        assert_eq!(sink.count, 6); // bg + strip + 3 chips + 1 inner focused fill
        s.open_context_anchor(0);
        sink.count = 0;
        render_shell(&s, &test_theme(), &mut sink);
        assert_eq!(sink.count, 8); // + anchor border & inner fill
    }
}
