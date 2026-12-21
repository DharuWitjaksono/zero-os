//! Snap Layouts and display-local Quick Settings boundary for Stage 6 (`desktop` profile).
//! Follows `docs/design/aurora-v1.3/STAGE-06-ui-oobe.md` Sections 3 & 4.

use crate::oobe::{AppearanceMode, NetworkCheckStatus};
use crate::{DisplayRect, TOP_STRIP_HEIGHT_PX};
use zero_compositor::Rect;

pub const DEFAULT_MIN_WINDOW_W: u32 = 320;
pub const DEFAULT_MIN_WINDOW_H: u32 = 240;

/// Window placement presets inside the owning display's logical work area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapPreset {
    Full,
    LeftHalf,
    RightHalf,
    TopLeftQuarter,
    TopRightQuarter,
    BottomLeftQuarter,
    BottomRightQuarter,
    PortraitTopHalf,
    PortraitBottomHalf,
}

/// Compute usable work area excluding the B1 Flat Top Workspace Strip.
pub const fn work_area(display: DisplayRect) -> DisplayRect {
    let strip = if TOP_STRIP_HEIGHT_PX > display.height {
        display.height
    } else {
        TOP_STRIP_HEIGHT_PX
    };
    DisplayRect::new(
        display.origin_x,
        display.origin_y.saturating_add(strip as i32),
        display.width,
        display.height.saturating_sub(strip),
    )
}

/// Compute snapped window geometry strictly within `display`'s work area,
/// respecting minimum window dimensions where the work area allows.
pub fn snap_rect(display: DisplayRect, preset: SnapPreset, min_w: u32, min_h: u32) -> Rect {
    let wa = work_area(display);
    let half_w = wa.width / 2;
    let half_h = wa.height / 2;
    let right_w = wa.width.saturating_sub(half_w);
    let bottom_h = wa.height.saturating_sub(half_h);

    let raw = match preset {
        SnapPreset::Full => Rect::new(wa.origin_x, wa.origin_y, wa.width, wa.height),
        SnapPreset::LeftHalf => Rect::new(wa.origin_x, wa.origin_y, half_w, wa.height),
        SnapPreset::RightHalf => Rect::new(
            wa.origin_x.saturating_add(half_w as i32),
            wa.origin_y,
            right_w,
            wa.height,
        ),
        SnapPreset::TopLeftQuarter => Rect::new(wa.origin_x, wa.origin_y, half_w, half_h),
        SnapPreset::TopRightQuarter => Rect::new(
            wa.origin_x.saturating_add(half_w as i32),
            wa.origin_y,
            right_w,
            half_h,
        ),
        SnapPreset::BottomLeftQuarter => Rect::new(
            wa.origin_x,
            wa.origin_y.saturating_add(half_h as i32),
            half_w,
            bottom_h,
        ),
        SnapPreset::BottomRightQuarter => Rect::new(
            wa.origin_x.saturating_add(half_w as i32),
            wa.origin_y.saturating_add(half_h as i32),
            right_w,
            bottom_h,
        ),
        SnapPreset::PortraitTopHalf => Rect::new(wa.origin_x, wa.origin_y, wa.width, half_h),
        SnapPreset::PortraitBottomHalf => Rect::new(
            wa.origin_x,
            wa.origin_y.saturating_add(half_h as i32),
            wa.width,
            bottom_h,
        ),
    };

    let enforced_w = raw.w.max(min_w).min(wa.width);
    let enforced_h = raw.h.max(min_h).min(wa.height);
    wa.clamp_rect(Rect::new(raw.x, raw.y, enforced_w, enforced_h))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Reboot,
    Shutdown,
}

/// Display-local Quick Settings popover state.
/// Kept strictly outside Workspace Overview per AURORA v1.3 Section 9.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuickSettingsState {
    pub open: bool,
    pub trigger_display: Option<usize>,
    pub appearance: AppearanceMode,
    pub reduced_motion: bool,
    pub network_status: NetworkCheckStatus,
    pub pending_power: Option<PowerAction>,
}

impl QuickSettingsState {
    pub const fn new() -> Self {
        Self {
            open: false,
            trigger_display: None,
            appearance: AppearanceMode::Light,
            reduced_motion: false,
            network_status: NetworkCheckStatus::Unchecked,
            pending_power: None,
        }
    }

    /// Open Quick Settings pinned to `display_id`; disallowed while Overview is active.
    pub fn open_on_display(&mut self, display_id: usize, overview_open: bool) -> bool {
        if overview_open {
            return false;
        }
        self.open = true;
        self.trigger_display = Some(display_id);
        true
    }

    /// Dismiss via `Escape` or outside click/tap.
    pub fn dismiss(&mut self) -> bool {
        if !self.open {
            return false;
        }
        self.open = false;
        self.trigger_display = None;
        self.pending_power = None;
        true
    }
}

impl Default for QuickSettingsState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_layouts_exclude_top_strip_and_cover_all_presets() {
        let landscape = DisplayRect::new(0, 0, 1280, 720);
        let full = snap_rect(
            landscape,
            SnapPreset::Full,
            DEFAULT_MIN_WINDOW_W,
            DEFAULT_MIN_WINDOW_H,
        );
        assert_eq!(full, Rect::new(0, 48, 1280, 672));

        let left = snap_rect(
            landscape,
            SnapPreset::LeftHalf,
            DEFAULT_MIN_WINDOW_W,
            DEFAULT_MIN_WINDOW_H,
        );
        let right = snap_rect(
            landscape,
            SnapPreset::RightHalf,
            DEFAULT_MIN_WINDOW_W,
            DEFAULT_MIN_WINDOW_H,
        );
        assert_eq!(left, Rect::new(0, 48, 640, 672));
        assert_eq!(right, Rect::new(640, 48, 640, 672));

        let br = snap_rect(
            landscape,
            SnapPreset::BottomRightQuarter,
            DEFAULT_MIN_WINDOW_W,
            DEFAULT_MIN_WINDOW_H,
        );
        assert_eq!(br, Rect::new(640, 384, 640, 336));
    }

    #[test]
    fn snap_layouts_handle_portrait_stack_and_negative_origin() {
        let portrait = DisplayRect::new(-1080, 0, 1080, 1920);
        let top = snap_rect(
            portrait,
            SnapPreset::PortraitTopHalf,
            DEFAULT_MIN_WINDOW_W,
            DEFAULT_MIN_WINDOW_H,
        );
        let bottom = snap_rect(
            portrait,
            SnapPreset::PortraitBottomHalf,
            DEFAULT_MIN_WINDOW_W,
            DEFAULT_MIN_WINDOW_H,
        );
        assert_eq!(top, Rect::new(-1080, 48, 1080, 936));
        assert_eq!(bottom, Rect::new(-1080, 984, 1080, 936));
    }

    #[test]
    fn quick_settings_stays_outside_overview_and_dismisses_cleanly() {
        let mut qs = QuickSettingsState::new();
        assert!(!qs.open_on_display(0, true));
        assert!(!qs.open);
        assert!(qs.open_on_display(1, false));
        assert_eq!(qs.trigger_display, Some(1));
        qs.pending_power = Some(PowerAction::Reboot);
        assert!(qs.dismiss());
        assert!(!qs.open);
        assert_eq!(qs.trigger_display, None);
        assert_eq!(qs.pending_power, None);
    }
}
