//! Logic-level model primitives and host unit tests for AURORA v1.3
//! Workspace Overview acceptance matrix cases (`KB-01..08`, `TC-01..07`,
//! `AX-01..03`, `MM-01..04`, `DPI-01..04`).
//!
//! Hardware/runtime behaviors (native keyboard delivery, touch arbitration,
//! screen-reader output, real display hotplug, and GPU rasterization) remain
//! `NOT TESTED` until validated on target hardware.

use crate::DisplayRect;
use zero_compositor::Rect;

pub const MAX_DISPLAYS: usize = 4;
pub const MAX_WINDOWS: usize = 16;
/// Provisional long-press recognition threshold (spec Section 3.2).
pub const TOUCH_LONG_PRESS_MS: u32 = 300;
/// Provisional touch-slop movement threshold after long-press (spec Section 3.2).
pub const TOUCH_SLOP_PX: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchOutcome {
    Ignored,
    MenuOpened,
    ScrollWon,
    DragStarted(u32),
    DropCancelled(u32),
    DropCommitted { window_id: u32, dest_ws: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchDragState {
    pub window_id: u32,
    pub source_workspace: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessibleRole {
    WorkspaceItem,
    WindowPreview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkspaceA11ySnapshot {
    pub role: AccessibleRole,
    pub workspace_id: usize,
    pub selected: bool,
    pub window_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowA11ySnapshot {
    pub role: AccessibleRole,
    pub window_id: u32,
    pub workspace_id: usize,
    pub display_id: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoliteAnnouncement {
    MoveSucceeded {
        window_id: u32,
        from_ws: usize,
        to_ws: usize,
        from_count: usize,
        to_count: usize,
        undo_available: bool,
    },
    MoveFailed {
        window_id: u32,
        from_ws: usize,
        attempted_ws: usize,
    },
}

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
        // Keep the intermediate in u64: saturating u32 multiplication would distort
        // large measurements before the final result can be clamped to the API range.
        let scaled = (logical_px as u64) * (self.scale_percent as u64) + 50;
        let physical = scaled / 100;
        if physical > u32::MAX as u64 {
            u32::MAX
        } else {
            physical as u32
        }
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
    pub active_window: Option<u32>,
    pub touch_drag: Option<TouchDragState>,
    pub last_announcement: Option<PoliteAnnouncement>,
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
            active_window: None,
            touch_drag: None,
            last_announcement: None,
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

    /// KB-08 / AX-03: commit `Move to Workspace` (source workspace excluded) and
    /// record an authoritative polite status announcement without stealing focus.
    pub fn move_window_to_workspace(&mut self, win_id: u32, dest_ws: usize) -> bool {
        let mut from_ws: Option<usize> = None;
        let mut i = 0;
        while i < MAX_WINDOWS {
            if let Some(win) = self.windows[i].as_mut() {
                if win.id == win_id {
                    from_ws = Some(win.workspace);
                    if win.workspace == dest_ws {
                        self.last_announcement = Some(PoliteAnnouncement::MoveFailed {
                            window_id: win_id,
                            from_ws: win.workspace,
                            attempted_ws: dest_ws,
                        });
                        return false;
                    }
                    win.workspace = dest_ws;
                    self.move_submenu_open = false;
                    self.anchor_open = false;
                    break;
                }
            }
            i += 1;
        }
        if let Some(src_ws) = from_ws {
            let from_count = self.workspace_window_count(src_ws);
            let to_count = self.workspace_window_count(dest_ws);
            self.last_announcement = Some(PoliteAnnouncement::MoveSucceeded {
                window_id: win_id,
                from_ws: src_ws,
                to_ws: dest_ws,
                from_count,
                to_count,
                undo_available: true,
            });
            true
        } else {
            false
        }
    }

    /// Count windows currently assigned to `workspace`.
    pub fn workspace_window_count(&self, workspace: usize) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < MAX_WINDOWS {
            if let Some(win) = self.windows[i] {
                if win.workspace == workspace {
                    count += 1;
                }
            }
            i += 1;
        }
        count
    }

    /// TC-01: tap a workspace tab to switch globally across all displays.
    pub fn touch_tap_workspace(&mut self, dest_ws: usize) -> bool {
        self.active_workspace = dest_ws;
        self.anchor_open = false;
        self.move_submenu_open = false;
        self.touch_drag = None;
        self.focus = Some(FocusTarget::WorkspaceStrip(dest_ws));
        true
    }

    /// TC-02: tap a window preview to activate it and leave Overview.
    pub fn touch_tap_window(&mut self, win_id: u32) -> bool {
        if self.find_window(win_id).is_none() {
            return false;
        }
        self.active_window = Some(win_id);
        self.overview_open = false;
        self.anchor_open = false;
        self.move_submenu_open = false;
        self.touch_drag = None;
        self.focus = Some(FocusTarget::WindowPreview(win_id));
        true
    }

    /// TC-03 / TC-04 / TC-05: arbitrate touch long-press, scroll, and drag start.
    /// Nested controls (e.g. more-actions button) must never start a drag.
    pub fn touch_gesture_on_preview(
        &mut self,
        win_id: u32,
        elapsed_ms: u32,
        move_px: u32,
        from_nested_control: bool,
    ) -> TouchOutcome {
        let win = match self.find_window(win_id) {
            Some(w) if self.overview_open => w,
            _ => return TouchOutcome::Ignored,
        };
        if elapsed_ms < TOUCH_LONG_PRESS_MS {
            if move_px >= TOUCH_SLOP_PX {
                return TouchOutcome::ScrollWon;
            }
            return TouchOutcome::Ignored;
        }
        if move_px >= TOUCH_SLOP_PX {
            if from_nested_control {
                return TouchOutcome::Ignored;
            }
            self.anchor_open = false;
            self.move_submenu_open = false;
            self.touch_drag = Some(TouchDragState {
                window_id: win_id,
                source_workspace: win.workspace,
            });
            return TouchOutcome::DragStarted(win_id);
        }
        self.focus = Some(FocusTarget::WindowPreview(win_id));
        self.anchor_open = true;
        self.move_submenu_open = false;
        TouchOutcome::MenuOpened
    }

    /// TC-06: finish an active touch drag; releasing outside a valid target
    /// restores the source without mutating window ownership.
    pub fn touch_end_drag(&mut self, dest_ws: Option<usize>) -> TouchOutcome {
        let drag = match self.touch_drag.take() {
            Some(d) => d,
            None => return TouchOutcome::Ignored,
        };
        match dest_ws {
            Some(target) if target != drag.source_workspace => {
                if self.move_window_to_workspace(drag.window_id, target) {
                    TouchOutcome::DropCommitted {
                        window_id: drag.window_id,
                        dest_ws: target,
                    }
                } else {
                    TouchOutcome::DropCancelled(drag.window_id)
                }
            }
            _ => TouchOutcome::DropCancelled(drag.window_id),
        }
    }

    /// AX-01: accessible metadata snapshot for a workspace strip item.
    pub fn a11y_workspace(&self, workspace_id: usize) -> WorkspaceA11ySnapshot {
        WorkspaceA11ySnapshot {
            role: AccessibleRole::WorkspaceItem,
            workspace_id,
            selected: self.active_workspace == workspace_id,
            window_count: self.workspace_window_count(workspace_id),
        }
    }

    /// AX-02: accessible metadata snapshot for a window preview item.
    pub fn a11y_window(&self, win_id: u32) -> Option<WindowA11ySnapshot> {
        let win = self.find_window(win_id)?;
        Some(WindowA11ySnapshot {
            role: AccessibleRole::WindowPreview,
            window_id: win.id,
            workspace_id: win.workspace,
            display_id: win.display_id,
        })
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
        assert_eq!(d150_neg.to_physical_px(u32::MAX), u32::MAX);
        // DPI-02 & DPI-03: edge anchor stays strictly inside trigger display (incl. negative X).
        let edge_anchor = Rect::new(-100, 1000, 220, 140);
        let clamped = d150_neg.clamp_anchor(edge_anchor);
        assert_eq!(clamped, Rect::new(-220, 940, 220, 140));
        // DPI-04: portrait vs landscape reflow axis.
        assert_eq!(d100.reflow_axis(), ReflowAxis::Horizontal);
        assert_eq!(portrait.reflow_axis(), ReflowAxis::Vertical);
    }

    #[test]
    fn tc_01_02_03_04_05_06_07_touch_contract() {
        let mut m = dual_display_model();
        m.open_overview(Some(10));

        // TC-01: tap workspace switches globally across all displays.
        assert!(m.touch_tap_workspace(2));
        assert_eq!(m.active_workspace, 2);
        assert_eq!(m.focus, Some(FocusTarget::WorkspaceStrip(2)));

        // TC-02: tap window preview activates window and leaves Overview.
        m.open_overview(None);
        assert!(!m.touch_tap_window(999)); // nonexistent window rejected
        assert!(m.touch_tap_window(10));
        assert_eq!(m.active_window, Some(10));
        assert!(!m.overview_open);

        // TC-03: long-press opens Context Anchor (no hover dependency).
        m.open_overview(None);
        assert_eq!(
            m.touch_gesture_on_preview(10, TOUCH_LONG_PRESS_MS, 0, false),
            TouchOutcome::MenuOpened
        );
        assert!(m.anchor_open);

        // TC-04: scroll before long-press threshold wins; no accidental menu.
        assert!(m.press_escape());
        assert_eq!(
            m.touch_gesture_on_preview(10, TOUCH_LONG_PRESS_MS - 1, TOUCH_SLOP_PX, false),
            TouchOutcome::ScrollWon
        );
        assert!(!m.anchor_open);

        // TC-05: long-press then drag starts after touch slop; nested control blocked.
        assert_eq!(
            m.touch_gesture_on_preview(10, TOUCH_LONG_PRESS_MS, TOUCH_SLOP_PX, true),
            TouchOutcome::Ignored
        );
        assert!(m.touch_drag.is_none());
        assert_eq!(
            m.touch_gesture_on_preview(10, TOUCH_LONG_PRESS_MS, TOUCH_SLOP_PX, false),
            TouchOutcome::DragStarted(10)
        );

        // TC-06: release outside valid target cancels and leaves state untouched.
        assert_eq!(m.touch_end_drag(None), TouchOutcome::DropCancelled(10));
        assert_eq!(m.find_window(10).unwrap().workspace, 1);

        // TC-07: menu alternative completes move without dragging.
        assert_eq!(
            m.touch_gesture_on_preview(10, TOUCH_LONG_PRESS_MS, 0, false),
            TouchOutcome::MenuOpened
        );
        assert!(m.open_move_submenu());
        assert!(m.move_window_to_workspace(10, 2));
        assert_eq!(m.find_window(10).unwrap().workspace, 2);
        assert!(!m.anchor_open && !m.move_submenu_open);
    }

    #[test]
    fn ax_01_02_03_a11y_semantics_and_no_focus_theft() {
        let mut m = dual_display_model();
        m.open_overview(Some(10));

        // AX-01: workspace item exposes role, selected state, and authoritative count.
        let ws1 = m.a11y_workspace(1);
        assert_eq!(ws1.role, AccessibleRole::WorkspaceItem);
        assert!(ws1.selected);
        assert_eq!(ws1.window_count, 2);
        let ws2 = m.a11y_workspace(2);
        assert!(!ws2.selected);
        assert_eq!(ws2.window_count, 0);

        // AX-02: window preview exposes role, id, workspace, and display identity.
        let w20 = m.a11y_window(20).unwrap();
        assert_eq!(w20.role, AccessibleRole::WindowPreview);
        assert_eq!(w20.window_id, 20);
        assert_eq!(w20.workspace_id, 1);
        assert_eq!(w20.display_id, 1);
        assert!(m.a11y_window(999).is_none());

        // AX-03: polite announcement only after commit/failure, never steals focus.
        let focus_before = m.focus;
        assert!(m.last_announcement.is_none());
        assert!(!m.move_window_to_workspace(10, 1));
        assert_eq!(
            m.last_announcement,
            Some(PoliteAnnouncement::MoveFailed {
                window_id: 10,
                from_ws: 1,
                attempted_ws: 1,
            })
        );
        assert_eq!(m.focus, focus_before);

        assert!(m.move_window_to_workspace(10, 2));
        assert_eq!(
            m.last_announcement,
            Some(PoliteAnnouncement::MoveSucceeded {
                window_id: 10,
                from_ws: 1,
                to_ws: 2,
                from_count: 1,
                to_count: 1,
                undo_available: true,
            })
        );
        assert_eq!(m.focus, focus_before);
    }
}
