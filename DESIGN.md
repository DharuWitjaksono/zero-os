# ZERO OS - DESIGN.md (AURORA v0.6 Visual Spec)

**Status:** **SPEC UPDATED — NOT YET VALIDATED** — Slide 01–18 dipertahankan utuh (*lossless*) dari `v0.5`, Slide 19–22 mengunci upgrade `v0.6`, Gate Section 10, target fallback non-GPU, & checklist QA race-condition.
**Authority:** `AURORA_OS_Visual_Blueprint_v0.6.pdf` (Desember 2026) — **supersedes** `v0.5` dan draft 3-pilar `AURORA v1.3` (Warm Neutral / Terracotta / Sage) di `docs/design/aurora-v1.3/`.
**Target Implementation:** `zero-compositor` (`0x00RRGGBB` opaque pixel contract) + `zero-shell` (`ShellTheme`) in `no_std` Rust.
**Target Budget:** `< 50 MB RAM` for the `desktop` profile (`minimal` excludes compositor/shell).

**Validation scope (Stage 6):** Bare-metal MSI `minimal` + `desktop-live` boot, live PS/2 OOBE and workspace switching **VALIDATED** at `d20e874` (`v0.6.1-baremetal`). Physical touch, accessibility/screen reader, hotplug and DPI remain `[DEFER]` / not tested. This does not validate the full visual specification or daily-driver UX. See README for evidence and caveats.

---

## 1. Identity Lock (50:50 DNA) & 3-Layer Firewall

### 1.1 Identity Pillars (Correcting v1.3 Drift)
- **50% Apple DNA (`DNA-A1`–`A6`):** optical clarity & typography (WCAG AA `>= 4.5:1`, no licensed macOS fonts), unified calm surfaces with mandatory **opaque non-GPU fallback**, 1:1 interruptible feedback, direct manipulation & Quick Look (MVP basic media), human-readable privacy & undo, optical geometry.
- **50% HarmonyOS DNA (`DNA-H1`–`H6`):** modular optional service cards, cross-context continuity, organic spatial grouping, fluid one-step windowing, ambient adaptation, Central Hub topology.
- **North Star:** *Calm Power* — simple to operate, rich in capability, coherent in every surface.

### 1.2 3-Layer Project Firewall
| Layer | Shared / Allowed | Strictly Forbidden |
| --- | --- | --- |
| **Layer 1: Shared Visual Spec (`v0.6`)** | 50:50 DNA (`A1–A6`, `H1–H6`), `24 px` icon grid grammar, 4 status semantics, `E0–E4` elevation, `TOUCH_TARGET_MIN_PX = 44`, opaque fallback contract | **CreativeFlow AI** palettes/tokens; treating **Windows 11** as an identity pillar (`OUT OF PILLAR` — secondary ergonomics reference only) |
| **Layer 2: WinRust (`E:\WinRust`)** | Win32 / GDI+ / DWM implementation, `common/src/style.rs` (`Style::Aurora`), `topbar`, `rust-explorer` | Mixing `no_std`, microkernel, capability IPC, or bare-metal assumptions from ZERO OS |
| **Layer 3: ZERO OS (`E:\zero-os`)** | `no_std` `zero-compositor` / `zero-shell`, clean-room implementation, `ALLOWED / EXCEPTION / FORBIDDEN` Rust policy | Copying Win32/GDI+ code from WinRust or proprietary Windows source/assets; GPLv3 binary code from `fursonek/smooth` (only MIT/Apache-2.0 sub-crates `motion`, `shapes`, `compose` may be referenced) |

---

## 2. Unified Color Tokens (`zero_compositor::Color`)

Reconciles `AURORA_OS_Visual_Blueprint_v0.6.pdf` (p. 17, **Light**) with `E:\WinRust\common\src\style.rs` `Style::Aurora` (**Dark**).
Superseded `v1.3` tokens (Warm Neutral / Terracotta / Sage: `#F4EFEA`, `#B85A3A`, `#5E7A65`, `#1E1B18`) are **no longer active**.

### 2.1 Bit Layout Note (GOP Framebuffer Contract)
- `zero_compositor::Color(u32)` stores pixels as **`0x00RRGGBB`** (`(r << 16) | (g << 8) | b`).
- Before binding `zero_compositor::PixelSink` directly to UEFI GOP `fb.rs`, verify the runtime `PixelFormat` (`PixelRedGreenBlueReserved8BitPerColor` vs `PixelBlueGreenRedReserved8BitPerColor`) and swizzle B/R channels if BGRX is reported.

### 2.2 Light (`v0.6` PDF), Dark (`WinRust Aurora`) & High-Contrast

| Token Role | `ShellTheme` Field | Light (`v0.6` PDF) | Dark (`WinRust Aurora`) | High-Contrast | Notes |
| --- | --- | --- | --- | --- | --- |
| Canvas / Background (`E0`) | `desktop_bg` | `#F4F6FA` (`0x00F4_F6FA`) | `#0B0E18` (`0x000B_0E18`) | `#000000` (`0x0000_0000`) | Desktop canvas behind workspace strip |
| Strip / Surface (`E1`) | `strip_bg` | `#E2E8F0` (`0x00E2_E8F0`) *(proposed)* | `#181E34` (`0x0018_1E34`) | `#000000` (`0x0000_0000`) | Top workspace strip (`B1`) |
| Chip Inactive / Line | `ws_inactive` | `#526075` (`0x0052_6075`) | `#2A3452` (`0x002A_3452`) | `#1A1A1A` (`0x001A_1A1A`) | Unselected, inactive workspace chip |
| Primary Accent | `ws_active` | `#0F766E` (`0x000F_766E`) *(Harmony)* | `#58C4FF` (`0x0058_C4FF`) *(Cyan)* | `#FFFF00` (`0x00FF_FF00`) | Active workspace chip fill |
| Selected / Secondary | `ws_selected` | `#1E293B` (`0x001E_293B`) *(Apple)* | `#212A48` (`0x0021_2A48`) | `#00FFFF` (`0x0000_FFFF`) | Selected workspace / secondary state |
| Text / Focus Ring | `ws_focus_ring` | `#0F172A` (`0x000F_172A`) *(Ink)* | `#F0F5FF` (`0x00F0_F5FF`) | `#FFFFFF` (`0x00FF_FFFF`) | 2 px outer keyboard focus ring |
| Anchor Surface (`E2`) | `anchor_bg` | `#FFFFFF` (`0x00FF_FFFF`) *(proposed)* | `#181E34` (`0x0018_1E34`) | `#000000` (`0x0000_0000`) | Context Anchor popover surface |
| Anchor Border / Dim | `anchor_border` | `#526075` (`0x0052_6075`) | `#8C9ABA` (`0x008C_9ABA`) | `#FFFFFF` (`0x00FF_FFFF`) | 2 px Context Anchor border |

*Semantic status rule (`v0.6` p. 16):* **Normal / Active**, **Positive / Safe**, **Attention / Check**, and **Critical / Risk** must never rely on color alone (pair with glyph/label/shape).

---

## 3. Elevation (`E0–E4`) & Opaque Non-GPU Fallback

- **`E0`:** Canvas / Wallpaper
- **`E1`:** Standard Windows & Cards
- **`E2`:** Menus / Context Anchors
- **`E3`:** Modals
- **`E4`:** Critical Prompts
- **Non-GPU Fallback:** `zero-compositor` currently renders opaque `0x00RRGGBB` rectangles (`PixelSink::fill_rect`), satisfying `DNA-A2` (*Reduced Transparency / Opaque Fallback*) by construction. When GPU composition is off or Reduced Transparency is active, all blur is replaced by solid `E0–E4` surfaces with text contrast `>= 4.5:1` (WCAG AA).

---

## 4. Iconography (`24 px` Grid) & Four Distinct States

- **Master grid:** `24 px` reference grid, consistent stroke `1.8–2.2 px` (`1.9 px` specimen default), corner radius `20–24%` of tile, optical margin (not blind mathematical center), monochrome-readable down to `16 px`.
- **Export targets (proposed):** master SVG + rasterized targets `16 / 20 / 24 / 32 / 48 / 64 / 128 / 256 px`.
- **ZERO OS delivery note:** `zero-shell` currently has no SVG parser or font rasterizer; icons must be pre-rasterized offline/statically once SVG masters are committed.
- **Required optical test scales:** `100%`, `125%`, `150%`, `200%`, and **`300%` (`288 DPI`)** (matching active 4K reference display `Dharu`).
- **Four distinct interactive states** (never rely on color alone):
  1. **Default / Selected:** full contrast (or `ws_selected` fill).
  2. **Hover:** subtle lift/border shift, no harsh glow (never required for touch).
  3. **Active:** clear selection ring + `ws_active` fill.
  4. **Disabled / Keyboard Focus:** disabled lowers contrast while keeping shape; keyboard focus uses a `2 px` outer `ws_focus_ring` border.

---

## 5. Layout, Touch, Scaling & Accessibility Baselines

- **Top workspace strip (`B1`):** `48` logical px tall (`TOP_STRIP_HEIGHT_PX = 48`).
- **Minimum touch target:** `44 x 44` logical px (`TOUCH_TARGET_MIN_PX = 44`).
- **Safe inset / anchor gap:** `12` logical px safe inset, `8` logical px anchor gap.
- **Per-display scaling:** all coordinates are logical units transformed per owning display; negative virtual-desktop origins (e.g. `(-1920, 0)`) are valid and must not be assumed `(0, 0)`.
- **Context Anchor containment:** popover placement and clamping stay strictly inside the trigger display's work area (`DisplayRect::clamp_rect`).
- **Typography:** crisp sans-serif UI font (font rasterizer & glyph metrics `NOT YET IMPLEMENTED` in `zero-shell`); never use licensed macOS fonts.
- **Reduced Motion:** remove spatial travel transitions while keeping instant, perceivable state changes.

---

## 6. Upgrade `v0.6` — Dynamic Pill, Keyboard-First & Resilience (Slides 19–22)

### 6.1 Dynamic Pill / Glass Islands & Temporary Stash (Slide 19)
- Adaptive capsule surface on the top edge/dock that expands only when needed (no static widget clutter).
- Temporary drag-and-drop **Stash**: recent clipboard history, dropped files, and screenshot previews ready to drag out to any app.
- Compact media controls, focus timer, and selected notifications in one glance.
- Subject to `DNA-A2`: mandatory opaque non-GPU fallback and no slow decorative animation.

### 6.2 Keyboard-First & IME Polish (Slide 19 — `OUT OF PILLAR` Ergonomics)
- Secondary ergonomics reference from `m1nuzz/flux-launcher` (not a visual identity pillar).
- **Horizon Launcher:** `Alt+Space`, app-first ranking, wraparound `ArrowUp`/`ArrowDown`, `Tab`/`Shift+Tab`, `ArrowRight` actions, layered `Esc`.
- **Multi-monitor & Game Mode:** spawns on the monitor under the cursor; suppresses hotkeys during fullscreen apps.
- **Safe Input/IME:** unified UTF-16 decoder for caret positioning and non-Latin character composition.

### 6.3 Shell Watchdog, `core`/`compose` Split & Physics (Slide 20)
- **Shell Watchdog (`< 1 MB`):** separate guard process saves panel/bar state, restores safe fallback on crash/kill, enforces anti-crash-loop (**no auto-restart if UI lived `< 60 s`**), and provides `--try` / `--restore` modes.
- **Separation of Concerns:**
  - `crates/core`: search ranking, panel state, navigation, timer, stash rules — pure Rust, `#![forbid(unsafe_code)]`, full host unit tests without GPU/OS.
  - `crates/compose`: glass/blur, shadows, typography, spring physics. Strict FFI boundary — never pass temporary buffer pointers to external rendering APIs.
- **Physics, Accessibility & Update:** interruptible springs (UI sleeps between events), Reduced Motion support, semantic names/values for screen readers, atomic self-update rollback if new build fails to start.

### 6.4 Gate Section 10: 100% Rust Classification & Target Resolutions (Slide 21)

| Status | Component / Technology | Condition / Reason |
| --- | --- | --- |
| `ALLOWED` | `crates/core`, layout engine, SVG parser, state machine, motion math, icon spec | `#![forbid(unsafe_code)]`, host-testable in CI without GPU. |
| `EXCEPTION` | Thin compositor/display/GPU & OS FFI adapters (`crates/compose` backend) | Isolated to 1 crate, mandatory `// SAFETY:` comments, buffer lifetime checks. |
| `FORBIDDEN` | WebView/Electron/JS runtime, `ArkTS`/`ArkUI`, `Everything IPC`, `VCRUNTIME140.dll`, GPLv3 code | Violates lightweight native Rust target & clean-room firewall. |

**Target VM / Resolutions:**
- Minimum (VM/Test): **`1280×720` @ `100%`**
- Standard Desktop: **`1920×1080` @ `100%` / `125%` / `150%`**
- Laptop HiDPI (16:10): **`2560×1600` @ `200%`**
- Compact Reflow: **`1024×600`** (stacked panels)

### 6.5 Manual UI Race-Condition Checklist (Slide 22)

| Test Scenario | Pass Criteria | Pattern Source | Status |
| --- | --- | --- | --- |
| Click-outside hide race | Clicking outside launcher/pill closes cleanly without flicker or click-through. | Flux Launcher | `NOT TESTED` |
| Drag-selection out of bounds | Releasing drag outside window terminates selection state cleanly. | Flux Launcher | `NOT TESTED` |
| `Alt+Up` recall & slider cancel | Query history scrolls up; canceling slider drag restores original value smoothly. | Flux Launcher | `NOT TESTED` |
| Crash recovery `< 60 s` | Watchdog restores safe fallback and does **not** trigger a restart-loop. | Smooth | `NOT TESTED` |
| Light/Dark & Opaque fallback | Real screenshots of all surfaces readable (`>= 4.5:1` WCAG AA) without GPU blur. | AURORA v0.5 | `NOT TESTED` |
| Fail-closed OS error | Failed open/action shows clear human-readable message, never a mysterious OS popup. | WinRust v0.5 | `NOT TESTED` |

*Release discipline (`v0.6`):* every prototype release must include reproducible build, SHA-256 hash, real Light + Dark + Opaque Fallback screenshots, honest `Known Issues`, and rollback test before daily use.

---

## 7. Deferred Items (`[DEFER]`)

Per `AURORA_OS_Visual_Blueprint_v0.6.pdf` (pp. 6, 13, 18, 22):
- Final squircle/easing mathematical formula & wallpaper-derived dynamic palette generation.
- Physical Super Device cross-device continuity.
- Multi-user pre-sign-in switcher.
- Controller nav (`LB`/`RB`, DualSense) & privacy masking.
- Daily-driver trial of `fursonek/smooth` `v0.4` (unsigned, build `26300`).
