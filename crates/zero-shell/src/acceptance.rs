//! Logic-level model primitives and host unit tests for AURORA v1.3
//! Workspace Overview acceptance matrix cases (`KB-01..08`, `MM-01..04`, `DPI-01..04`).
//!
//! Hardware/runtime behaviors (native keyboard delivery, touch arbitration,
//! screen-reader output, real display hotplug, and GPU rasterization) remain
//! `NOT TESTED` until validated on target hardware.

use crate::DisplayRect;
use zero_compositor::Rect;

pub const MAX_DISPLAYS: usize = 4;
pub const MAX_WINDOWS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflowAxis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayInfo {
    pub id: usize,
    pub rect: DisplayRect,
    pub scale_percent: u16,
    pub is_primary: bool,
    pub connected: bool,
}

impl DisplayInfo {
    pub const fn new(id: usize, rect: DisplayRect, scale_percent: u16, is_primary: bool) -> Self {
        Self {
            id,
            rect,
            scale_percent,
            is_primary,
            connected: true,
        }
    }

    /// Convert a logical pixel measurement using this display's DPI scale.
    pub const fn to_physical_px(&self, logical_px: u32) -> u32 {
        (logical_px.saturating_mul(self.scale_percent as u32) + 50) / 100
    }

    /// Portrait displays reflow preview groups vertically; landscape horizontally.
    pub const fn reflow_axis(&self) -> ReflowAxis {
        if self.rect.height > self.rect.width {
            ReflowAxis::Vertical
        } else {
            ReflowAxis::Horizontal
        }
    }

    /// Clamp a Context Anchor popover strictly inside this display's bounds
    /// (never crossing onto a neighboring monitor, including negative origins).
    pub fn clamp_anchor(&self, anchor: Rect) -> Rect {
        self.rect.clamp_rect(anchor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowEntry {
    pub id: u32,
    pub workspace: usize,
    pub display_id: usize,
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusTarget {
    WorkspaceStrip(usize),
    WindowPreview(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrowDirection {
    Left,
    Right,
    Up,
    Down,
}

/// Minimal state model for Overview focus, nested Context Anchor menu,
/// multi-monitor global workspace, and hot-unplug clamping.
pub struct OverviewModel {
    pub active_workspace: usize,
    pub overview_open: bool,
    pub anchor_open: bool,
    pub move_submenu_open: bool,
    pub focus: Option<FocusTarget>,
    pub return_focus: Option<FocusTarget>,
    pub displays: [Option<DisplayInfo>; MAX_DISPLAYS],
    pub windows: [Option<WindowEntry>; MAX_WINDOWS],
}

impl OverviewModel {
    pub const fn new(active_workspace: usize) -> Self {
        Self {
            active_workspace,
            overview_open: false,
            anchor_open: false,
            move_submenu_open: false,
            focus: None,
            return_focus: None,
            displays: [None; MAX_DISPLAYS],
            windows: [None; MAX_WINDOWS],
        }
    }

    pub fn add_display(&mut self, display: DisplayInfo) -> bool {
        if display.id >= MAX_DISPLAYS {
            return false;
        }
        self.displays[display.id] = Some(display);
        true
    }

    pub fn add_window(&mut self, window: WindowEntry) -> bool {
        let mut i = 0;
        while i < MAX_WINDOWS {
            if self.windows[i].is_none() {
                self.windows[i] = Some(window);
                return true;
            }
            i += 1;
        }
        false
    }

    /// KB-01 / KB-02: open Overview from a focused window or workspace strip.
    pub fn open_overview(&mut self, focused_window: Option<u32>) {
        self.overview_open = true;
        self.anchor_open = false;
        self.move_submenu_open = false;
        let initial = match focused_window {
            Some(win_id) if self.find_window(win_id).is_some() => {
                FocusTarget::WindowPreview(win_id)
            }
            _ => FocusTarget::WorkspaceStrip(self.active_workspace),
        };
        self.focus = Some(initial);
        self.return_focus = Some(initial);
    }

    /// KB-06: open Context Anchor on the currently focused window preview.
    pub fn open_context_anchor(&mut self) -> bool {
        if !self.overview_open {
            return false;
        }
        if let Some(FocusTarget::WindowPreview(_)) = self.focus {
            self.anchor_open = true;
            self.move_submenu_open = false;
            true
        } else {
            false
        }
    }

    /// Open `Move to Workspace` submenu inside Context Anchor.
    pub fn open_move_submenu(&mut self) -> bool {
        if !self.anchor_open {
            return false;
        }
        self.move_submenu_open = true;
        true
    }

    /// KB-07: Escape closes one transient layer at a time (submenu -> anchor -> overview).
    pub fn press_escape(&mut self) -> bool {
        if self.move_submenu_open {
            self.move_submenu_open = false;
            return true;
        }
        if self.anchor_open {
            self.anchor_open = false;
            return true;
        }
        if self.overview_open {
            self.overview_open = false;
            self.focus = self.return_focus;
            return true;
        }
        false
    }

    /// KB-08: commit `Move to Workspace` (source workspace excluded).
    pub fn move_window_to_workspace(&mut self, win_id: u32, dest_ws: usize) -> bool {
        let mut i = 0;
        while i < MAX_WINDOWS {
            if let Some(win) = self.windows[i].as_mut() {
                if win.id == win_id {
                    if win.workspace == dest_ws {
                        return false;
                    }
                    win.workspace = dest_ws;
                    self.move_submenu_open = false;
                    self.anchor_open = false;
                    return true;
                }
            }
            i += 1;
        }
        false
    }

    /// MM-02: move window to another connected display while preserving workspace ownership.
    pub fn move_window_to_display(&mut self, win_id: u32, dest_display_id: usize) -> bool {
        let dest_rect = match self.displays.get(dest_display_id).and_then(|d| *d) {
            Some(d) if d.connected => d.rect,
            _ => return false,
        };
        let mut i = 0;
        while i < MAX_WINDOWS {
            if let Some(win) = self.windows[i].as_mut() {
                if win.id == win_id {
                    win.display_id = dest_display_id;
                    win.rect = dest_rect.clamp_rect(win.rect);
                    return true;
                }
            }
            i += 1;
        }
        false
    }

    /// MM-03: disconnect a secondary display and clamp affected windows onto primary.
    pub fn disconnect_display(&mut self, display_id: usize) -> bool {
        let primary = match self.primary_display() {
            Some(p) if p.id != display_id => p,
            _ => return false,
        };
        if let Some(d) = self.displays[display_id].as_mut() {
            d.connected = false;
        } else {
            return false;
        }
        let mut i = 0;
        while i < MAX_WINDOWS {
            if let Some(win) = self.windows[i].as_mut() {
                if win.display_id == display_id {
                    win.display_id = primary.id;
                    win.rect = primary.rect.clamp_rect(win.rect);
                }
            }
            i += 1;
        }
        true
    }

    /// MM-04: reconnect a display without automatically moving windows back.
    pub fn reconnect_display(&mut self, display_id: usize) -> bool {
        if let Some(d) = self.displays.get_mut(display_id).and_then(|d| d.as_mut()) {
            d.connected = true;
            true
        } else {
            false
        }
    }

    fn primary_display(&self) -> Option<DisplayInfo> {
        let mut i = 0;
        while i < MAX_DISPLAYS {
            if let Some(d) = self.displays[i] {
                if d.is_primary && d.connected {
                    return Some(d);
                }
            }
            i += 1;
        }
        None
    }

    pub fn find_window(&self, win_id: u32) -> Option<WindowEntry> {
        let mut i = 0;
        while i < MAX_WINDOWS {
            if let Some(win) = self.windows[i] {
                if win.id == win_id {
                    return Some(win);
                }
            }
            i += 1;
        }
        None
    }

    /// KB-05: move focus spatially to the nearest window preview in `dir`
    /// within the active workspace (center-to-center Manhattan distance).
    pub fn move_preview_focus(&mut self, dir: ArrowDirection) -> bool {
        if !self.overview_open {
            return false;
        }
        let current_id = match self.focus {
            Some(FocusTarget::WindowPreview(id)) => id,
            _ => return false,
        };
        let cur = match self.find_window(current_id) {
            Some(w) => w,
            None => return false,
        };
        let cur_cx = cur.rect.x.saturating_add((cur.rect.w / 2) as i32);
        let cur_cy = cur.rect.y.saturating_add((cur.rect.h / 2) as i32);

        let mut best: Option<(u32, u64)> = None;
        let mut i = 0;
        while i < MAX_WINDOWS {
            if let Some(cand) = self.windows[i] {
                if cand.id != current_id && cand.workspace == self.active_workspace {
                    let cx = cand.rect.x.saturating_add((cand.rect.w / 2) as i32);
                    let cy = cand.rect.y.saturating_add((cand.rect.h / 2) as i32);
                    let dx = (cx as i64) - (cur_cx as i64);
                    let dy = (cy as i64) - (cur_cy as i64);
                    let in_dir = match dir {
                        ArrowDirection::Left => dx < 0,
                        ArrowDirection::Right => dx > 0,
                        ArrowDirection::Up => dy < 0,
                        ArrowDirection::Down => dy > 0,
                    };
                    if in_dir {
                        let score = dx.unsigned_abs().saturating_add(dy.unsigned_abs());
                        let is_better = match best {
                            Some((_, best_score)) => score < best_score,
                            None => true,
                        };
                        if is_better {
                            best = Some((cand.id, score));
                        }
                    }
                }
            }
            i += 1;
        }

        if let Some((next_id, _)) = best {
            self.focus = Some(FocusTarget::WindowPreview(next_id));
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dual_display_model() -> OverviewModel {
        let mut m = OverviewModel::new(1);
        m.add_display(DisplayInfo::new(
            0,
            DisplayRect::new(0, 0, 1920, 1080),
            100,
            true,
        ));
        m.add_display(DisplayInfo::new(
            1,
            DisplayRect::new(-1920, 0, 1920, 1080),
            150,
            false,
        ));
        m.add_window(WindowEntry {
            id: 10,
            workspace: 1,
            display_id: 0,
            rect: Rect::new(100, 100, 600, 400),
        });
        m.add_window(WindowEntry {
            id: 20,
            workspace: 1,
            display_id: 1,
            rect: Rect::new(-1600, 120, 500, 350),
        });
        m
    }

    #[test]
    fn kb_01_02_open_overview_initial_focus() {
        let mut m = dual_display_model();
        m.open_overview(Some(10));
        assert_eq!(m.focus, Some(FocusTarget::WindowPreview(10)));
        m.open_overview(None);
        assert_eq!(m.focus, Some(FocusTarget::WorkspaceStrip(1)));
    }

    #[test]
    fn kb_05_spatial_preview_grid_navigation() {
        let mut m = OverviewModel::new(1);
        m.add_window(WindowEntry {
            id: 1,
            workspace: 1,
            display_id: 0,
            rect: Rect::new(0, 0, 200, 100),
        });
        m.add_window(WindowEntry {
            id: 2,
            workspace: 1,
            display_id: 0,
            rect: Rect::new(300, 0, 200, 100),
        });
        m.add_window(WindowEntry {
            id: 3,
            workspace: 1,
            display_id: 0,
            rect: Rect::new(0, 200, 200, 100),
        });
        m.open_overview(Some(1));
        assert!(m.move_preview_focus(ArrowDirection::Right));
        assert_eq!(m.focus, Some(FocusTarget::WindowPreview(2)));
        assert!(m.move_preview_focus(ArrowDirection::Left));
        assert_eq!(m.focus, Some(FocusTarget::WindowPreview(1)));
        assert!(m.move_preview_focus(ArrowDirection::Down));
        assert_eq!(m.focus, Some(FocusTarget::WindowPreview(3)));
        assert!(m.move_preview_focus(ArrowDirection::Up));
        assert_eq!(m.focus, Some(FocusTarget::WindowPreview(1)));
        assert!(!m.move_preview_focus(ArrowDirection::Left));
    }

    #[test]
    fn kb_06_07_08_nested_menu_escape_and_keyboard_move() {
        let mut m = dual_display_model();
        m.open_overview(Some(10));
        assert!(m.open_context_anchor());
        assert!(m.open_move_submenu());
        assert!(m.press_escape()); // closes submenu
        assert!(!m.move_submenu_open && m.anchor_open);
        assert!(m.press_escape()); // closes anchor
        assert!(!m.anchor_open && m.overview_open);
        assert!(m.open_context_anchor());
        assert!(!m.move_window_to_workspace(10, 1)); // source excluded
        assert!(m.move_window_to_workspace(10, 2));
        assert_eq!(m.find_window(10).unwrap().workspace, 2);
        assert!(m.press_escape()); // closes overview & restores focus
        assert!(!m.overview_open);
        assert_eq!(m.focus, Some(FocusTarget::WindowPreview(10)));
    }

    #[test]
    fn mm_01_02_03_04_global_workspace_and_hot_unplug() {
        let mut m = dual_display_model();
        // MM-01: global workspace applies across both displays.
        assert_eq!(m.find_window(10).unwrap().workspace, m.active_workspace);
        assert_eq!(m.find_window(20).unwrap().workspace, m.active_workspace);
        // MM-02: moving window to another display preserves workspace.
        assert!(m.move_window_to_display(10, 1));
        let w10 = m.find_window(10).unwrap();
        assert_eq!(w10.display_id, 1);
        assert_eq!(w10.workspace, 1);
        // MM-03: disconnect secondary clamps windows onto primary.
        assert!(m.disconnect_display(1));
        assert_eq!(m.find_window(20).unwrap().display_id, 0);
        assert_eq!(m.find_window(20).unwrap().rect.x, 0);
        // MM-04: reconnect does not auto-move windows back.
        assert!(m.reconnect_display(1));
        assert_eq!(m.find_window(20).unwrap().display_id, 0);
    }

    #[test]
    fn dpi_01_02_03_04_scaling_anchor_and_reflow() {
        let d100 = DisplayInfo::new(0, DisplayRect::new(0, 0, 1920, 1080), 100, true);
        let d150_neg = DisplayInfo::new(1, DisplayRect::new(-1920, 0, 1920, 1080), 150, false);
        let portrait = DisplayInfo::new(2, DisplayRect::new(1920, 0, 1080, 1920), 100, false);
        // DPI-01: per-display logical -> physical scaling.
        assert_eq!(d100.to_physical_px(44), 44);
        assert_eq!(d150_neg.to_physical_px(44), 66);
        // DPI-02 & DPI-03: edge anchor stays strictly inside trigger display (incl. negative X).
        let edge_anchor = Rect::new(-100, 1000, 220, 140);
        let clamped = d150_neg.clamp_anchor(edge_anchor);
        assert_eq!(clamped, Rect::new(-220, 940, 220, 140));
        // DPI-04: portrait vs landscape reflow axis.
        assert_eq!(d100.reflow_axis(), ReflowAxis::Horizontal);
        assert_eq!(portrait.reflow_axis(), ReflowAxis::Vertical);
    }
}
