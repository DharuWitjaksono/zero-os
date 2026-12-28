# ZERO OS Design — AURORA v0.6 Visual Specification

**Status:** SPECIFICATION UPDATED — NOT YET FULLY VALIDATED  
**Authority:** AURORA OS Visual Blueprint v0.6 (December 2026). This specification supersedes the v0.5 palette and the v1.3 Warm Neutral / Terracotta / Sage draft in docs/design/aurora-v1.3/.  
**Implementation target:** zero-compositor (opaque 0x00RRGGBB pixel contract) and zero-shell (ShellTheme) in no_std Rust.  
**Memory target:** less than 50 MB for the desktop profile. The minimal profile excludes the compositor and shell.

Stage 6 bare-metal boot, OOBE interaction, and workspace switching were validated on the v0.6.1-baremetal path. Physical touch, screen-reader integration, display hotplug, physical DPI validation, and the complete visual specification remain unvalidated. See the repository README and evidence index for scope.

## 1. Identity and project boundaries

### 1.1 Identity pillars

AURORA follows a 50:50 design reference balance:

- **Apple-inspired principles:** optical clarity, typography, calm surfaces, direct manipulation, human-readable privacy, undo, and predictable feedback.
- **HarmonyOS-inspired principles:** modular service cards, cross-context continuity, spatial grouping, fluid windowing, ambient adaptation, and a central hub topology.

The design north star is **Calm Power**: simple to operate, capable, and visually coherent.

Accessibility requirements include WCAG AA text contrast of at least 4.5:1. Status must never rely on color alone; pair color with a label, glyph, shape, or other perceivable cue. Do not use licensed macOS fonts.

### 1.2 Project separation

| Project layer | Allowed scope | Prohibited scope |
|---|---|---|
| Shared visual specification | AURORA v0.6 tokens, 24 px icon grid, semantic states, E0–E4 elevation, and opaque fallback contract. | CreativeFlow AI palettes/tokens and treating Windows 11 as an identity pillar. |
| WinRust | Win32, GDI+, DWM implementation, Style::Aurora, topbar, and rust-explorer. | Mixing ZERO OS no_std, microkernel, capability IPC, or bare-metal assumptions into WinRust. |
| ZERO OS | Clean-room no_std Rust implementation using zero-compositor and zero-shell. | Copying Win32/GDI+ code, proprietary Windows assets, or GPLv3 binaries. |

Windows 11 is a secondary ergonomics reference only. WinRust and Horizon Launcher remain separate product tracks. The ZERO OS kernel must not depend on Windows implementation details.

## 2. Pixel and color contract

### 2.1 Pixel layout

zero-compositor::Color stores pixels as 0x00RRGGBB:

- Red: bits 23:16
- Green: bits 15:8
- Blue: bits 7:0
- High byte: reserved and zero

Before binding PixelSink directly to the UEFI GOP framebuffer, inspect the runtime PixelFormat. Swizzle red and blue when the firmware reports BGRX rather than RGBX.

### 2.2 Theme tokens

| Token role | ShellTheme field | Light | Dark | High contrast |
|---|---|---|---|---|
| Canvas | desktop_bg | #F4F6FA | #0B0E18 | #000000 |
| Strip / surface | strip_bg | #E2E8F0 | #181E34 | #000000 |
| Inactive workspace | ws_inactive | #526075 | #2A3452 | #1A1A1A |
| Active workspace | ws_active | #0F766E | #58C4FF | #FFFF00 |
| Selected workspace | ws_selected | #1E293B | #212A48 | #00FFFF |
| Focus ring | ws_focus_ring | #0F172A | #F0F5FF | #FFFFFF |
| Context Anchor surface | anchor_bg | #FFFFFF | #181E34 | #000000 |
| Context Anchor border | anchor_border | #526075 | #8C9ABA | #FFFFFF |

The v1.3 Warm Neutral / Terracotta / Sage palette is historical and is not an active token set.

### 2.3 Semantic status

Use four distinct status categories:

1. Normal / Active
2. Positive / Safe
3. Attention / Check
4. Critical / Risk

Never communicate a status through color alone.

## 3. Elevation and opaque fallback

- **E0:** desktop canvas and wallpaper.
- **E1:** standard windows and cards.
- **E2:** menus and Context Anchor popovers.
- **E3:** modal dialogs.
- **E4:** critical prompts.

The non-GPU fallback must use opaque E0–E4 surfaces. When GPU composition is unavailable or Reduced Transparency is enabled, replace blur with solid surfaces while maintaining at least 4.5:1 text contrast. The existing rectangle renderer uses opaque 0x00RRGGBB pixels; this does not validate a complete compositor or the full visual system.

## 4. Iconography and interaction states

- Master icon grid: 24 logical px.
- Default stroke range: 1.8–2.2 px, with 1.9 px as the specimen default.
- Corner radius: approximately 20–24% of the tile size.
- Icons must remain legible at 16 px and should support 16, 20, 24, 32, 48, 64, 128, and 256 px exports.
- The current zero-shell path has no SVG parser or font rasterizer. Assets must be pre-rasterized offline until those components exist.
- Required optical review scales: 100%, 125%, 150%, 200%, and 300%.

Keep these states visually distinct:

1. Default / selected
2. Hover
3. Active
4. Disabled and keyboard focus

Keyboard focus requires a visible 2 px outer ring. Hover must not be required for touch operation. Disabled controls must remain identifiable.

## 5. Layout, touch, scaling, and accessibility

- Top workspace strip: 48 logical px.
- Minimum touch target: 44 × 44 logical px.
- Safe inset: 12 logical px.
- Context Anchor gap: 8 logical px.
- Use per-display logical coordinates and transforms. Negative virtual-desktop origins are valid.
- Context Anchor placement must remain within the trigger display work area.
- Typography requires a crisp sans-serif font; a font rasterizer and glyph metrics are not yet implemented in zero-shell.
- Reduced Motion removes spatial travel while retaining immediate, perceivable state changes.

## 6. v0.6 interaction and resilience targets

### 6.1 Dynamic Pill and temporary Stash

The top-edge capsule may expand only when content requires it. The temporary Stash may expose recent clipboard history, dropped files, and screenshot previews. Compact media controls, a focus timer, and selected notifications may be shown. All such surfaces must preserve the opaque fallback contract and avoid decorative animation that delays interaction.

### 6.2 Keyboard-first launcher and input

Horizon Launcher design targets include Alt+Space, application-first ranking, wraparound arrow navigation, Tab/Shift+Tab region traversal, Right to open actions, and layered Escape behavior. Fullscreen Game Mode must avoid intercepting game hotkeys. A unified UTF-16 input path is a future requirement for caret positioning and non-Latin composition.

### 6.3 Watchdog and rendering separation

The future shell watchdog target is less than 1 MB and must restore a safe fallback after a shell crash. It must avoid restart loops when a UI process repeatedly exits before reaching a healthy lifetime.

Keep pure state and navigation logic separate from the rendering backend. The core logic should be host-testable and, where possible, use forbid(unsafe_code). FFI and GPU/rendering boundaries must remain narrow, documented, and explicit about buffer ownership and lifetime.

## 7. Engineering gates and validation

The following are design targets, not completed implementation claims:

- Native SVG parsing, font rasterization, and production icon assets.
- GPU composition, blur, shadows, and spring physics.
- Shell watchdog, crash recovery, and atomic update rollback.
- Keyboard, touch, assistive-technology, hotplug, and mixed-DPI runtime acceptance.
- Reproducible Light, Dark, and Opaque Fallback captures with SHA-256 provenance.

The historical v1.3 workspace specification and Stage 6 interaction specification remain reference documents only. They do not override this AURORA v0.6 authority.

## 8. Deferred design work

- Mathematical squircle/easing definitions and wallpaper-derived palette generation.
- Physical cross-device continuity.
- Multi-user pre-sign-in switching.
- Controller navigation and privacy masking.
- A daily-driver evaluation of external components. License and clean-room restrictions continue to apply.
