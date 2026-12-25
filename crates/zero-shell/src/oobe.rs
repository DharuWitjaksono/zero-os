//! 4-step OOBE (Out-of-Box Experience) state machine for the `desktop` profile.
//! Follows `docs/design/aurora-v1.3/STAGE-06-ui-oobe.md` Section 2.

use crate::{ShellTheme, TOP_STRIP_HEIGHT_PX};
use zero_compositor::{PixelSink, Rect};

/// Provisional touch gesture thresholds from AURORA v1.3 Section 3.2.
pub const OOBE_PROVISIONAL_LONG_PRESS_MS: u16 = 300;
pub const OOBE_PROVISIONAL_TOUCH_SLOP_PX: u16 = 8;
pub const MAX_PROFILE_NAME_LEN: usize = 32;

/// The four sequential OOBE steps defined in `STAGE-06-ui-oobe.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OobeStep {
    WelcomeAppearance = 0,
    DisplayScaling = 1,
    InputAccessibility = 2,
    LocalProfileNetwork = 3,
}

impl OobeStep {
    pub const ALL: [Self; 4] = [
        Self::WelcomeAppearance,
        Self::DisplayScaling,
        Self::InputAccessibility,
        Self::LocalProfileNetwork,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn next(self) -> Option<Self> {
        match self {
            Self::WelcomeAppearance => Some(Self::DisplayScaling),
            Self::DisplayScaling => Some(Self::InputAccessibility),
            Self::InputAccessibility => Some(Self::LocalProfileNetwork),
            Self::LocalProfileNetwork => None,
        }
    }

    pub const fn prev(self) -> Option<Self> {
        match self {
            Self::WelcomeAppearance => None,
            Self::DisplayScaling => Some(Self::WelcomeAppearance),
            Self::InputAccessibility => Some(Self::DisplayScaling),
            Self::LocalProfileNetwork => Some(Self::InputAccessibility),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Locale {
    EnUs,
    IdId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppearanceMode {
    Light,
    Dark,
    HighContrast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayScale {
    Scale100,
    Scale150,
}

impl DisplayScale {
    pub const fn percent(self) -> u16 {
        match self {
            Self::Scale100 => 100,
            Self::Scale150 => 150,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayOrientation {
    Landscape,
    Portrait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardLayout {
    Us,
    Id,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkCheckStatus {
    Unchecked,
    Checking,
    Online,
    Offline,
}

/// Configuration collected across the 4-step OOBE flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OobeConfig {
    // Step 1: Welcome & Appearance
    pub locale: Locale,
    pub appearance: AppearanceMode,
    pub reduced_motion: bool,
    // Step 2: Display & Scaling
    pub scale: DisplayScale,
    pub orientation: DisplayOrientation,
    pub context_anchor_clamped: bool,
    // Step 3: Input & Accessibility
    pub keyboard_layout: KeyboardLayout,
    pub long_press_ms: u16,
    pub touch_slop_px: u16,
    pub screen_reader_announcements: bool,
    // Step 4: Local Profile & Network Check
    pub profile_name: [u8; MAX_PROFILE_NAME_LEN],
    pub profile_name_len: usize,
    pub network_status: NetworkCheckStatus,
}

impl OobeConfig {
    pub const fn default_config() -> Self {
        Self {
            locale: Locale::EnUs,
            appearance: AppearanceMode::Light,
            reduced_motion: false,
            scale: DisplayScale::Scale100,
            orientation: DisplayOrientation::Landscape,
            context_anchor_clamped: true,
            keyboard_layout: KeyboardLayout::Us,
            long_press_ms: OOBE_PROVISIONAL_LONG_PRESS_MS,
            touch_slop_px: OOBE_PROVISIONAL_TOUCH_SLOP_PX,
            screen_reader_announcements: false,
            profile_name: [0; MAX_PROFILE_NAME_LEN],
            profile_name_len: 0,
            network_status: NetworkCheckStatus::Unchecked,
        }
    }

    /// Set a local account/profile name up to `MAX_PROFILE_NAME_LEN` valid UTF-8 bytes.
    /// Returns `false` if `name` is empty/whitespace-padded, contains controls, is invalid UTF-8,
    /// or is too long.
    pub fn set_profile_name(&mut self, name: &[u8]) -> bool {
        if !valid_profile_name(name) {
            return false;
        }
        self.profile_name = [0; MAX_PROFILE_NAME_LEN];
        let mut i = 0;
        while i < name.len() {
            self.profile_name[i] = name[i];
            i += 1;
        }
        self.profile_name_len = name.len();
        true
    }

    pub fn profile_name_bytes(&self) -> &[u8] {
        &self.profile_name[..self.profile_name_len]
    }
}

fn valid_profile_name(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > MAX_PROFILE_NAME_LEN {
        return false;
    }
    let Ok(text) = core::str::from_utf8(name) else {
        return false;
    };
    !text.trim().is_empty() && text == text.trim() && !text.chars().any(char::is_control)
}

/// Keyboard input supported by OOBE for navigation, editing, and option changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OobeKey {
    Tab,
    ShiftTab,
    Enter,
    Space,
    Escape,
    Character(u8),
    Backspace,
    ArrowUp,
    ArrowDown,
}

/// Outcomes produced when handling keyboard navigation in OOBE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OobeTransition {
    FocusMoved { focus_index: usize },
    StepChanged { step: OobeStep },
    Completed,
    Cancelled,
    ProfileChanged,
    ConfigChanged,
    NoOp,
}

/// Zero-heap state machine driving the 4-step `desktop` OOBE flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OobeState {
    pub step: OobeStep,
    pub focus_index: usize,
    pub completed: bool,
    pub cancelled: bool,
    pub config: OobeConfig,
}

impl OobeState {
    pub const fn new() -> Self {
        Self {
            step: OobeStep::WelcomeAppearance,
            focus_index: 0,
            completed: false,
            cancelled: false,
            config: OobeConfig::default_config(),
        }
    }

    /// Number of interactive controls on the active step (for roving `Tab`/`Shift+Tab`).
    pub const fn step_control_count(&self) -> usize {
        match self.step {
            OobeStep::WelcomeAppearance => 3, // locale, appearance, reduced motion
            OobeStep::DisplayScaling => 3,    // scale, orientation, anchor clamp confirm
            OobeStep::InputAccessibility => 3, // keyboard layout, thresholds, screen reader
            OobeStep::LocalProfileNetwork => 3, // profile name, network check, launch button
        }
    }

    /// Move to the next step; returns `false` if already completed, cancelled, or on the last step.
    pub fn advance(&mut self) -> bool {
        if self.completed || self.cancelled {
            return false;
        }
        if let Some(next) = self.step.next() {
            self.step = next;
            self.focus_index = 0;
            true
        } else {
            false
        }
    }

    /// Return to the previous step; returns `false` if already on step 1 or terminal.
    pub fn back(&mut self) -> bool {
        if self.completed || self.cancelled {
            return false;
        }
        if let Some(prev) = self.step.prev() {
            self.step = prev;
            self.focus_index = 0;
            true
        } else {
            false
        }
    }

    /// Finalize OOBE and launch Workspace 1.
    /// Allowed only on the focused launch control with a valid local profile name.
    pub fn complete(&mut self) -> bool {
        if self.completed || self.cancelled {
            return false;
        }
        if self.step != OobeStep::LocalProfileNetwork
            || self.focus_index != 2
            || self.config.profile_name_len > MAX_PROFILE_NAME_LEN
            || !valid_profile_name(self.config.profile_name_bytes())
        {
            return false;
        }
        self.completed = true;
        true
    }

    fn append_profile_byte(&mut self, byte: u8) -> bool {
        if self.step != OobeStep::LocalProfileNetwork
            || self.focus_index != 0
            || !(byte.is_ascii_alphanumeric() || byte == b' ')
            || self.config.profile_name_len == MAX_PROFILE_NAME_LEN
            || (byte == b' '
                && (self.config.profile_name_len == 0
                    || self.config.profile_name[self.config.profile_name_len - 1] == b' '))
        {
            return false;
        }
        self.config.profile_name[self.config.profile_name_len] = byte;
        self.config.profile_name_len += 1;
        true
    }

    fn remove_profile_byte(&mut self) -> bool {
        if self.step != OobeStep::LocalProfileNetwork
            || self.focus_index != 0
            || self.config.profile_name_len == 0
        {
            return false;
        }
        self.config.profile_name_len -= 1;
        self.config.profile_name[self.config.profile_name_len] = 0;
        true
    }

    fn adjust_focused_option(&mut self, increment: bool) -> bool {
        match (self.step, self.focus_index) {
            (OobeStep::WelcomeAppearance, 0) => {
                self.config.locale = match self.config.locale {
                    Locale::EnUs => Locale::IdId,
                    Locale::IdId => Locale::EnUs,
                };
            }
            (OobeStep::WelcomeAppearance, 1) => {
                self.config.appearance = match (self.config.appearance, increment) {
                    (AppearanceMode::Light, true) | (AppearanceMode::HighContrast, false) => {
                        AppearanceMode::Dark
                    }
                    (AppearanceMode::Dark, true) => AppearanceMode::HighContrast,
                    (AppearanceMode::Dark, false) => AppearanceMode::Light,
                    (AppearanceMode::HighContrast, true) => AppearanceMode::Light,
                    (AppearanceMode::Light, false) => AppearanceMode::HighContrast,
                };
            }
            (OobeStep::WelcomeAppearance, 2) => {
                self.config.reduced_motion = !self.config.reduced_motion;
            }
            (OobeStep::DisplayScaling, 0) => {
                self.config.scale = match self.config.scale {
                    DisplayScale::Scale100 => DisplayScale::Scale150,
                    DisplayScale::Scale150 => DisplayScale::Scale100,
                };
            }
            (OobeStep::DisplayScaling, 1) => {
                self.config.orientation = match self.config.orientation {
                    DisplayOrientation::Landscape => DisplayOrientation::Portrait,
                    DisplayOrientation::Portrait => DisplayOrientation::Landscape,
                };
            }
            (OobeStep::DisplayScaling, 2) => {
                self.config.context_anchor_clamped = !self.config.context_anchor_clamped;
            }
            (OobeStep::InputAccessibility, 0) => {
                self.config.keyboard_layout = match self.config.keyboard_layout {
                    KeyboardLayout::Us => KeyboardLayout::Id,
                    KeyboardLayout::Id => KeyboardLayout::Us,
                };
            }
            (OobeStep::InputAccessibility, 1) => {
                if increment {
                    self.config.long_press_ms = if self.config.long_press_ms == 300 {
                        500
                    } else {
                        300
                    };
                    self.config.touch_slop_px = if self.config.touch_slop_px == 8 {
                        16
                    } else {
                        8
                    };
                } else {
                    self.config.long_press_ms = if self.config.long_press_ms == 500 {
                        300
                    } else {
                        500
                    };
                    self.config.touch_slop_px = if self.config.touch_slop_px == 16 {
                        8
                    } else {
                        16
                    };
                }
            }
            (OobeStep::InputAccessibility, 2) => {
                self.config.screen_reader_announcements = !self.config.screen_reader_announcements;
            }
            _ => return false,
        }
        true
    }

    /// Process a keyboard navigation event following `STAGE-06-ui-oobe.md`.
    pub fn handle_key(&mut self, key: OobeKey) -> OobeTransition {
        if self.completed || self.cancelled {
            return OobeTransition::NoOp;
        }
        match key {
            OobeKey::Tab => {
                let count = self.step_control_count();
                self.focus_index = (self.focus_index + 1) % count;
                OobeTransition::FocusMoved {
                    focus_index: self.focus_index,
                }
            }
            OobeKey::ShiftTab => {
                let count = self.step_control_count();
                self.focus_index = (self.focus_index + count - 1) % count;
                OobeTransition::FocusMoved {
                    focus_index: self.focus_index,
                }
            }
            OobeKey::Enter => {
                if self.advance() {
                    OobeTransition::StepChanged { step: self.step }
                } else if self.focus_index < 2 {
                    self.focus_index += 1;
                    OobeTransition::FocusMoved {
                        focus_index: self.focus_index,
                    }
                } else if self.complete() {
                    OobeTransition::Completed
                } else {
                    OobeTransition::NoOp
                }
            }
            OobeKey::Space
                if self.step == OobeStep::LocalProfileNetwork && self.focus_index == 0 =>
            {
                if self.append_profile_byte(b' ') {
                    OobeTransition::ProfileChanged
                } else {
                    OobeTransition::NoOp
                }
            }
            OobeKey::Space
                if self.step == OobeStep::LocalProfileNetwork && self.focus_index == 2 =>
            {
                if self.complete() {
                    OobeTransition::Completed
                } else {
                    OobeTransition::NoOp
                }
            }
            OobeKey::Space => {
                if self.adjust_focused_option(true) {
                    OobeTransition::ConfigChanged
                } else {
                    OobeTransition::NoOp
                }
            }
            OobeKey::Character(byte) => {
                if self.append_profile_byte(byte) {
                    OobeTransition::ProfileChanged
                } else {
                    OobeTransition::NoOp
                }
            }
            OobeKey::Backspace => {
                if self.remove_profile_byte() {
                    OobeTransition::ProfileChanged
                } else {
                    OobeTransition::NoOp
                }
            }
            OobeKey::ArrowUp | OobeKey::ArrowDown => {
                let increment = key == OobeKey::ArrowDown;
                if self.adjust_focused_option(increment) {
                    OobeTransition::ConfigChanged
                } else {
                    OobeTransition::NoOp
                }
            }
            OobeKey::Escape => {
                if self.back() {
                    OobeTransition::StepChanged { step: self.step }
                } else {
                    self.cancelled = true;
                    OobeTransition::Cancelled
                }
            }
        }
    }
}

impl Default for OobeState {
    fn default() -> Self {
        Self::new()
    }
}

/// Render a minimal centered 4-step OOBE card inside the display work area (below the top strip).
/// Uses `ShellTheme` tokens from `DESIGN.md` so OOBE stays decoupled from hardcoded colors.
pub fn render_oobe_panel(state: &OobeState, theme: &ShellTheme, sink: &mut impl PixelSink) {
    let w = sink.width();
    let h = sink.height();
    let work_y = TOP_STRIP_HEIGHT_PX.min(h);
    let work_h = h.saturating_sub(work_y);
    if w == 0 || work_h == 0 || state.completed || state.cancelled {
        return;
    }

    let card_w = w.saturating_sub(48).min(560);
    let card_h = work_h.saturating_sub(48).min(320);
    let card_x = (w.saturating_sub(card_w)) / 2;
    let card_y = work_y.saturating_add(work_h.saturating_sub(card_h) / 2);

    let card = Rect::new(card_x as i32, card_y as i32, card_w, card_h);
    if let Some((cx, cy, cw, ch)) = card.clip_to_viewport(w, h) {
        sink.fill_rect(cx, cy, cw, ch, theme.anchor_border.as_u32());
        if cw > 4 && ch > 4 {
            sink.fill_rect(cx + 2, cy + 2, cw - 4, ch - 4, theme.anchor_bg.as_u32());
        }
        // Draw 4 step progress segments along the top of the card.
        let inner_w = cw.saturating_sub(32);
        let gap: u32 = 8;
        let seg_w = inner_w.saturating_sub(gap * 3) / 4;
        if seg_w > 0 && ch > 28 {
            let sy = cy.saturating_add(16);
            let active_idx = state.step.index();
            let mut idx = 0;
            while idx < 4 {
                let sx = cx
                    .saturating_add(16)
                    .saturating_add((idx as u32).saturating_mul(seg_w.saturating_add(gap)));
                let color = match idx.cmp(&active_idx) {
                    core::cmp::Ordering::Equal => theme.ws_active,
                    core::cmp::Ordering::Less => theme.ws_selected,
                    core::cmp::Ordering::Greater => theme.ws_inactive,
                };
                sink.fill_rect(sx, sy, seg_w, 8, color.as_u32());
                idx += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_all_four_steps_and_completes_with_local_profile() {
        let mut oobe = OobeState::new();
        assert_eq!(oobe.step, OobeStep::WelcomeAppearance);
        assert!(!oobe.complete());

        assert_eq!(
            oobe.handle_key(OobeKey::Enter),
            OobeTransition::StepChanged {
                step: OobeStep::DisplayScaling
            }
        );
        assert_eq!(
            oobe.handle_key(OobeKey::Enter),
            OobeTransition::StepChanged {
                step: OobeStep::InputAccessibility
            }
        );
        assert_eq!(
            oobe.handle_key(OobeKey::Enter),
            OobeTransition::StepChanged {
                step: OobeStep::LocalProfileNetwork
            }
        );

        // The last step first moves focus from profile input through network status to launch.
        assert_eq!(
            oobe.handle_key(OobeKey::Enter),
            OobeTransition::FocusMoved { focus_index: 1 }
        );
        assert!(!oobe.completed);

        oobe.handle_key(OobeKey::ShiftTab);
        assert!(oobe.config.set_profile_name(b"dharu"));
        assert_eq!(oobe.config.profile_name_bytes(), b"dharu");
        oobe.config.network_status = NetworkCheckStatus::Offline;
        // Offline local profile is allowed (no cloud lock-in).
        oobe.handle_key(OobeKey::Tab);
        oobe.handle_key(OobeKey::Tab);
        assert_eq!(oobe.handle_key(OobeKey::Enter), OobeTransition::Completed);
        assert!(oobe.completed);
    }

    #[test]
    fn tab_and_shift_tab_wrap_within_step() {
        let mut oobe = OobeState::new();
        assert_eq!(
            oobe.handle_key(OobeKey::ShiftTab),
            OobeTransition::FocusMoved { focus_index: 2 }
        );
        assert_eq!(
            oobe.handle_key(OobeKey::Tab),
            OobeTransition::FocusMoved { focus_index: 0 }
        );
        assert_eq!(
            oobe.handle_key(OobeKey::Tab),
            OobeTransition::FocusMoved { focus_index: 1 }
        );
    }

    #[test]
    fn space_activates_focused_options_without_skipping_steps() {
        let mut oobe = OobeState::new();
        assert_eq!(
            oobe.handle_key(OobeKey::Space),
            OobeTransition::ConfigChanged
        );
        assert_eq!(oobe.step, OobeStep::WelcomeAppearance);
        assert_eq!(oobe.config.locale, Locale::IdId);

        oobe.handle_key(OobeKey::Tab);
        assert_eq!(
            oobe.handle_key(OobeKey::Space),
            OobeTransition::ConfigChanged
        );
        assert_eq!(oobe.step, OobeStep::WelcomeAppearance);
        assert_eq!(oobe.config.appearance, AppearanceMode::Dark);
    }

    #[test]
    fn escape_steps_back_then_cancels_at_step_one() {
        let mut oobe = OobeState::new();
        assert!(oobe.advance());
        assert_eq!(oobe.step, OobeStep::DisplayScaling);
        assert_eq!(
            oobe.handle_key(OobeKey::Escape),
            OobeTransition::StepChanged {
                step: OobeStep::WelcomeAppearance
            }
        );
        assert_eq!(oobe.handle_key(OobeKey::Escape), OobeTransition::Cancelled);
        assert!(oobe.cancelled);
        assert!(!oobe.advance());
        assert_eq!(oobe.handle_key(OobeKey::Enter), OobeTransition::NoOp);
    }

    #[test]
    fn provisional_defaults_and_profile_bounds() {
        let mut cfg = OobeConfig::default_config();
        assert_eq!(cfg.scale.percent(), 100);
        assert!(cfg.context_anchor_clamped);
        assert_eq!(cfg.long_press_ms, OOBE_PROVISIONAL_LONG_PRESS_MS);
        assert_eq!(cfg.touch_slop_px, OOBE_PROVISIONAL_TOUCH_SLOP_PX);
        assert!(!cfg.set_profile_name(b""));
        assert!(!cfg.set_profile_name(b"   "));
        assert!(!cfg.set_profile_name(b" dharu"));
        assert!(!cfg.set_profile_name(b"dharu "));
        assert!(!cfg.set_profile_name(&[b'a'; MAX_PROFILE_NAME_LEN + 1]));
        assert!(!cfg.set_profile_name(&[0xFF]));
    }

    #[test]
    fn completion_rejects_invalid_directly_mutated_profile_name() {
        let mut oobe = OobeState::new();
        oobe.step = OobeStep::LocalProfileNetwork;
        oobe.config.profile_name[..3].copy_from_slice(b"   ");
        oobe.config.profile_name_len = 3;
        oobe.focus_index = 2;
        assert_eq!(oobe.handle_key(OobeKey::Enter), OobeTransition::NoOp);
        assert!(!oobe.completed);
    }

    #[test]
    fn live_keys_enter_edit_and_complete_local_profile() {
        let mut oobe = OobeState::new();
        for expected in [
            OobeStep::DisplayScaling,
            OobeStep::InputAccessibility,
            OobeStep::LocalProfileNetwork,
        ] {
            assert_eq!(
                oobe.handle_key(OobeKey::Enter),
                OobeTransition::StepChanged { step: expected }
            );
        }
        assert_eq!(
            oobe.handle_key(OobeKey::Enter),
            OobeTransition::FocusMoved { focus_index: 1 }
        );
        oobe.handle_key(OobeKey::ShiftTab);
        assert_eq!(
            oobe.handle_key(OobeKey::Character(b'a')),
            OobeTransition::ProfileChanged
        );
        assert_eq!(
            oobe.handle_key(OobeKey::Character(b' ')),
            OobeTransition::ProfileChanged
        );
        assert_eq!(
            oobe.handle_key(OobeKey::Character(b'b')),
            OobeTransition::ProfileChanged
        );
        assert_eq!(oobe.config.profile_name_bytes(), b"a b");
        assert_eq!(
            oobe.handle_key(OobeKey::Backspace),
            OobeTransition::ProfileChanged
        );
        assert_eq!(oobe.config.profile_name_bytes(), b"a ");
        assert_eq!(
            oobe.handle_key(OobeKey::Backspace),
            OobeTransition::ProfileChanged
        );
        assert_eq!(oobe.config.profile_name_bytes(), b"a");
        oobe.handle_key(OobeKey::Tab);
        oobe.handle_key(OobeKey::Tab);
        assert_eq!(oobe.handle_key(OobeKey::Enter), OobeTransition::Completed);
    }

    #[test]
    fn profile_input_rejects_empty_spaces_and_overflow() {
        let mut oobe = OobeState {
            step: OobeStep::LocalProfileNetwork,
            ..OobeState::new()
        };
        oobe.handle_key(OobeKey::Character(b' '));
        assert_eq!(oobe.config.profile_name_len, 0);
        for _ in 0..MAX_PROFILE_NAME_LEN {
            oobe.handle_key(OobeKey::Character(b'x'));
        }
        oobe.handle_key(OobeKey::Character(b'y'));
        assert_eq!(oobe.config.profile_name_len, MAX_PROFILE_NAME_LEN);
    }

    #[test]
    fn arrow_keys_adjust_the_focused_accessibility_option() {
        let mut oobe = OobeState::new();
        oobe.handle_key(OobeKey::Tab);
        assert_eq!(oobe.focus_index, 1);
        assert_eq!(oobe.config.appearance, AppearanceMode::Light);
        assert_eq!(
            oobe.handle_key(OobeKey::ArrowDown),
            OobeTransition::ConfigChanged
        );
        assert_eq!(oobe.config.appearance, AppearanceMode::Dark);
        assert_eq!(
            oobe.handle_key(OobeKey::ArrowUp),
            OobeTransition::ConfigChanged
        );
        assert_eq!(oobe.config.appearance, AppearanceMode::Light);
    }

    #[test]
    fn render_oobe_panel_draws_card_and_four_steps_only_when_active() {
        struct CountSink {
            w: u32,
            h: u32,
            count: usize,
        }
        impl PixelSink for CountSink {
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

        let theme = ShellTheme::aurora_light();
        let mut sink = CountSink {
            w: 1280,
            h: 800,
            count: 0,
        };
        let mut oobe = OobeState::new();
        render_oobe_panel(&oobe, &theme, &mut sink);
        assert_eq!(sink.count, 6); // border + inner + 4 progress segments

        sink.count = 0;
        oobe.cancelled = true;
        render_oobe_panel(&oobe, &theme, &mut sink);
        assert_eq!(sink.count, 0);
    }
}
