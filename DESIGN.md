# ZERO OS - DESIGN.md (AURORA v0.5 Visual Lock)

**Status:** **LOCKED (Visual System, 50:50 DNA & 3-Layer Firewall)** — SVG master assets, font rasterizer, and final squircle/easing formulas remain `PENDING` / `[DEFER]`.
**Authority:** `AURORA_OS_Visual_Blueprint_v0.5.pdf` (Desember 2026) — **supersedes** the `AURORA v1.3` 3-pillar draft (Warm Neutral / Terracotta / Sage) documented in `docs/design/aurora-v1.3/`.
**Target Implementation:** `zero-compositor` (`0x00RRGGBB` opaque pixel contract) + `zero-shell` (`ShellTheme`) in `no_std` Rust.
**Target Budget:** `< 50 MB RAM` for the `desktop` profile (`minimal` excludes compositor/shell).

---

## 1. Identity Lock (50:50 DNA) & 3-Layer Firewall

### 1.1 Identity Pillars (Correcting v1.3 Drift)
- **50% Apple DNA (`DNA-A1`–`A6`):** optical clarity & typography (WCAG AA `>= 4.5:1`, no licensed macOS fonts), unified calm surfaces with mandatory **opaque non-GPU fallback**, 1:1 interruptible feedback, direct manipulation & Quick Look (MVP basic media), human-readable privacy & undo, optical geometry.
- **50% HarmonyOS DNA (`DNA-H1`–`H6`):** modular optional service cards, cross-context continuity, organic spatial grouping, fluid one-step windowing, ambient adaptation, Central Hub topology.
- **North Star:** *Calm Power* — simple to operate, rich in capability, coherent in every surface.

### 1.2 3-Layer Project Firewall
| Layer | Shared / Allowed | Strictly Forbidden |
| --- | --- | --- |
| **Layer 1: Shared Visual Spec (`v0.5`)** | 50:50 DNA (`A1–A6`, `H1–H6`), `24 px` icon grid grammar, 4 status semantics, `E0–E4` elevation, `TOUCH_TARGET_MIN_PX = 44`, opaque fallback contract | **CreativeFlow AI** palettes/tokens; treating **Windows 11** as an identity pillar (`OUT OF PILLAR` — secondary ergonomics reference only) |
| **Layer 2: WinRust (`E:\WinRust`)** | Win32 / GDI+ / DWM implementation, `common/src/style.rs` (`Style::Aurora`), `topbar`, `rust-explorer` | Mixing `no_std`, microkernel, capability IPC, or bare-metal assumptions from ZERO OS |
| **Layer 3: ZERO OS (`E:\zero-os`)** | `no_std` `zero-compositor` / `zero-shell`, clean-room implementation, `ALLOWED / EXCEPTION / FORBIDDEN` Rust policy | Copying Win32/GDI+ code from WinRust or proprietary Windows source/assets |

---

## 2. Unified Color Tokens (`zero_compositor::Color`)

Reconciles `AURORA_OS_Visual_Blueprint_v0.5.pdf` (p. 17, **Light**) with `E:\WinRust\common\src\style.rs` `Style::Aurora` (**Dark**).
Superseded `v1.3` tokens (Warm Neutral / Terracotta / Sage: `#F4EFEA`, `#B85A3A`, `#5E7A65`, `#1E1B18`) are **no longer active as the design lock**. *Runtime sync note:* `kernel/zero-kernel/src/fb.rs` (`default_shell_theme()`), the unit-test theme in `crates/zero-shell/src/oobe.rs`, and the `palette=warm_neutral ok` serial assertion in `scripts/qemu-boot-test.sh` still render the historical `v0.6.0-baremetal` (`v1.3`) values pending a dedicated runtime palette-migration PR.

### 2.1 Bit Layout Note (GOP Framebuffer Contract)
- `zero_compositor::Color(u32)` stores pixels as **`0x00RRGGBB`** (`(r << 16) | (g << 8) | b`).
- Runtime `PixelFormat` verification and swizzling are **implemented** (`900380d`, `BOOT_INFO_VERSION = 3`): `uefi-loader` populates `PixelFormat` (`Unknown` / `Bgrx` / `Rgbx`), `fb::init` fails closed on `Unknown`, and `encode_pixel` swizzles R/B channels when `Rgbx` is reported.

### 2.2 Light (`v0.5` PDF), Dark (`WinRust Style::Aurora`) & High-Contrast

| Token Role | `ShellTheme` Field | Light (`v0.5` PDF) | Dark (`WinRust Aurora`) | High-Contrast | Notes |
| --- | --- | --- | --- | --- | --- |
| Canvas / Background (`E0`) | `desktop_bg` | `#F4F6FA` (`0x00F4_F6FA`) | `#0B0E18` (`0x000B_0E18`) | `#000000` (`0x0000_0000`) | Desktop canvas behind workspace strip |
| Strip / Surface (`E1`) | `strip_bg` | `#E2E8F0` (`0x00E2_E8F0`) *(proposed)* | `#181E34` (`0x0018_1E34`) | `#000000` (`0x0000_0000`) | Top workspace strip (`B1`) |
| Chip Inactive / Line | `ws_inactive` | `#526075` (`0x0052_6075`) | `#2A3452` (`0x002A_3452`) | `#1A1A1A` (`0x001A_1A1A`) | Unselected, inactive workspace chip |
| Primary Accent | `ws_active` | `#0F766E` (`0x000F_766E`) *(Harmony)* | `#58C4FF` (`0x0058_C4FF`) *(Cyan)* | `#FFFF00` (`0x00FF_FF00`) | Active workspace chip fill |
| Selected / Secondary | `ws_selected` | `#1E293B` (`0x001E_293B`) *(Apple)* | `#212A48` (`0x0021_2A48`) | `#00FFFF` (`0x0000_FFFF`) | Selected workspace / secondary state |
| Text / Focus Ring | `ws_focus_ring` | `#0F172A` (`0x000F_172A`) *(Ink)* | `#F0F5FF` (`0x00F0_F5FF`) | `#FFFFFF` (`0x00FF_FFFF`) | 2 px outer keyboard focus ring |
| Anchor Surface (`E2`) | `anchor_bg` | `#FFFFFF` (`0x00FF_FFFF`) *(proposed)* | `#181E34` (`0x0018_1E34`) | `#000000` (`0x0000_0000`) | Context Anchor popover surface |
| Anchor Border / Dim | `anchor_border` | `#526075` (`0x0052_6075`) | `#8C9ABA` (`0x008C_9ABA`) | `#FFFFFF` (`0x00FF_FFFF`) | 2 px Context Anchor border |

*Semantic status rule (`v0.5` p. 16):* **Normal / Active**, **Positive / Safe**, **Attention / Check**, and **Critical / Risk** must never rely on color alone (pair with glyph/label/shape).

---

## 3. Elevation (`E0–E4`) & Opaque Non-GPU Fallback

- **`E0`:** Canvas / Wallpaper
- **`E1`:** Standard Windows & Cards
- **`E2`:** Menus / Context Anchors
- **`E3`:** Modals
- **`E4`:** Critical Prompts
- **Non-GPU Fallback:** `zero-compositor` currently renders opaque `0x00RRGGBB` rectangles (`PixelSink::fill_rect`), satisfying `DNA-A2` (*Reduced Transparency / Opaque Fallback*) by construction. Translucent/glass effects are strictly optional layers above an opaque base.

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

## 6. Deferred Items (`[DEFER]`)

Per `AURORA_OS_Visual_Blueprint_v0.5.pdf` (pp. 6, 13, 18):
- Final squircle/easing mathematical formula.
- Physical Super Device cross-device continuity.
- Multi-user pre-sign-in switcher.
- Wallpaper-derived dynamic palette generation.