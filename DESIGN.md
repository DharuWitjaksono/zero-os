# ZERO OS — DESIGN.md (AURORA v1.3 Visual Lock)

**Status:** **LOCKED (Palette Family & Interaction Contract)** — exact SVG hex verification `PENDING` until the `.svg` sources from `AURORA_Workspace_Input_Display_Validation_v1.3.zip` are committed.  
**Design Direction:** **Spatial Desk** — **B1 Flat Top Workspace Strip** + **Context Anchor** popover.  
**Target Implementation:** `zero-compositor` (`0x00RRGGBB` pixel contract) + `zero-shell` (`ShellTheme`) in `no_std` Rust.  
**Target Budget:** `< 50 MB RAM` for the `desktop` profile (`minimal` excludes compositor/shell).

---

## 1. Visual Lock Decision (Reconciling `CONTESTED` Palette)

- **Locked palette family:** **Warm Neutral / Terracotta / Sage** (matching the AURORA v1.3 Workspace Overview static validation mockups).
- **Superseded / historical note:** Earlier backlog Cool Slate/Blue tokens (`#172235`, `#F4F6FA`, `#3979C9`, `#8B7AD1`) are **NOT** the active Visual Lock palette and must not be used in new `zero-shell` defaults.

## 2. Color Tokens (`PROVISIONAL` Working Values → `zero_compositor::Color`)

Because the companion `.svg`/`.png` files are not yet committed to this repo, the exact hex values below are **provisional working tokens** aligned to the locked **Warm Neutral / Terracotta / Sage** family. Replace/confirm them after inspecting the committed `.svg` sources.

### 2.1 Bit Layout Note (GOP Framebuffer Contract)
- `zero_compositor::Color(u32)` stores pixels as **`0x00RRGGBB`** (`(r << 16) | (g << 8) | b`).
- Before binding `zero_compositor::PixelSink` directly to UEFI GOP `fb.rs`, verify the runtime `PixelFormat` (`PixelRedGreenBlueReserved8BitPerColor` vs `PixelBlueGreenRedReserved8BitPerColor`) and swizzle B/R channels if BGRX is reported.

### 2.2 Light Appearance (Primary) & Dark / High-Contrast Targets

| Token | `ShellTheme` Field | Light (`PROVISIONAL`) | Dark (`PROVISIONAL`) | High-Contrast (`PROVISIONAL`) | Role |
| --- | --- | --- | --- | --- | --- |
| `canvas.warm` | `desktop_bg` | `#F4EFEA` (`0x00F4_EFEA`) | `#1E1B18` (`0x001E_1B18`) | `#000000` (`0x0000_0000`) | Desktop canvas behind workspace strip |
| `surface.strip` | `strip_bg` | `#E8E0D6` (`0x00E8_E0D6`) | `#2A2520` (`0x002A_2520`) | `#000000` (`0x0000_0000`) | B1 Flat Top Workspace Strip background |
| `chip.inactive` | `ws_inactive` | `#DDD3C7` (`0x00DD_D3C7`) | `#38312B` (`0x0038_312B`) | `#1A1A1A` (`0x001A_1A1A`) | Unselected, inactive workspace chip |
| `accent.terracotta` | `ws_active` | `#B85A3A` (`0x00B8_5A3A`) | `#D0714F` (`0x00D0_714F`) | `#FFFF00` (`0x00FF_FF00`) | Active workspace chip fill |
| `accent.sage` | `ws_selected` | `#5E7A65` (`0x005E_7A65`) | `#7C9A83` (`0x007C_9A83`) | `#00FFFF` (`0x0000_FFFF`) | Selected workspace / secondary state |
| `focus.ring` | `ws_focus_ring` | `#2B211A` (`0x002B_211A`) | `#F5EFE8` (`0x00F5_EFE8`) | `#FFFFFF` (`0x00FF_FFFF`) | 2 px outer keyboard focus ring |
| `surface.anchor` | `anchor_bg` | `#FAF7F3` (`0x00FA_F7F3`) | `#312B25` (`0x0031_2B25`) | `#000000` (`0x0000_0000`) | Context Anchor popover surface |
| `border.anchor` | `anchor_border` | `#9E8F80` (`0x009E_8F80`) | `#8A7B6D` (`0x008A_7B6D`) | `#FFFFFF` (`0x00FF_FFFF`) | 2 px Context Anchor border |

## 3. Four Distinct Interactive States (Locked Rule)

Per AURORA v1.3 Section 2.5, these four states must **never** share the same treatment:
1. **Selected workspace:** `accent.sage` fill (indicates which workspace is shown globally across displays).
2. **Active window / active workspace:** `accent.terracotta` fill (indicates current ownership / active focus target).
3. **Keyboard focus:** 2 px outer `focus.ring` border (shape/boundary cue — must never rely on color alone).
4. **Pointer hover:** subtle lightness/border shift (never required for touch; zero hover-only functionality).

## 4. Layout, Touch, Scaling & Typography Baselines

- **Top workspace strip (`B1`):** `48` logical px tall (`TOP_STRIP_HEIGHT_PX = 48`).
- **Minimum touch target:** `44 × 44` logical px (`TOUCH_TARGET_MIN_PX = 44`).
- **Safe inset / anchor gap:** `12` logical px safe inset, `8` logical px anchor gap (from Section 6.1).
- **Per-display scaling:** all coordinates are logical units transformed per owning display; negative virtual-desktop origins (e.g. `(-1920, 0)`) are valid and must not be assumed `(0, 0)`.
- **Context Anchor containment:** popover placement and clamping stay strictly inside the trigger display's work area (`DisplayRect::clamp_rect`).
- **Typography:** crisp sans-serif UI font (font rasterizer & glyph metrics `NOT YET IMPLEMENTED` in `zero-shell`); crisp `1×` / `1.5×` scaling without blurry bitmap stretches.
- **Reduced Motion:** remove spatial travel transitions while keeping instant, perceivable state changes.
