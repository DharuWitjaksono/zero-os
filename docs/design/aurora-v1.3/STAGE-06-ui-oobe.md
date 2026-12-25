# Stage 6 — UI, OOBE, Quick Settings, Snap Layouts & Shortcut Map

**Status:** **LOCKED (Scope & Shortcut Policy)** — `#![no_std]` models (`oobe.rs`, `layout.rs`, `acceptance.rs`, `input.rs`), GOP `PixelFormat` swizzle (`900380d`), PS/2 `IRQ1` ring buffer, and `v0.6.0-baremetal` MSI smoke boot (`f4867c3`) are validated; full runtime UI (font rasterizer, window manager, `v0.5` pixel migration, `< 50 MB RAM` measurement, `TC-01..07`, `AX-01..03`) remains `PENDING` / `NOT TESTED`.  
**Design Authority:** [`DESIGN.md`](../../../DESIGN.md) (**AURORA v0.5 Visual Lock**, superseding the historical `v1.3` Warm Neutral / Terracotta / Sage palette; live `fb.rs` pixels still pending migration). Interaction, layout, and shortcut policies remain sourced from [`AURORA_Workspace_Overview_Interaction_Spec_v1.3.md`](./AURORA_Workspace_Overview_Interaction_Spec_v1.3.md).

---

## 1. Profile Scope (`desktop` vs `minimal`)

| Profile Feature | Included | Excluded / Deferred |
| --- | --- | --- |
| `minimal` | Kernel boot, PMM/VMM/W^X, SMP/LAPIC/TLB shootdown, AHCI RO, VirtIO-net/smoltcp, GOP fallback banner (`fb.rs`) | `zero-compositor`, `zero-shell`, OOBE, Quick Settings, Snap Layouts |
| `desktop` | Everything in `minimal` + `zero-compositor` + `zero-shell` + B1 Top Strip + Context Anchor + 4-step OOBE + Quick Settings + Snap Layouts | Heavy GPU/3D effects; must target `< 50 MB RAM` |

## 2. 4-Step OOBE (Out-of-Box Experience)

First-boot flow for the `desktop` profile (keyboard-navigable with `Tab`/`Shift+Tab`/`Enter`/`Escape`, touch target `>= 44×44` logical px):

1. **Welcome & Appearance:** Language/locale selection, appearance mode (`Light` / `Dark` / `High Contrast`), and Reduced Motion toggle.
2. **Display & Scaling:** Verify detected primary/secondary monitors, logical scale (`100%` / `150%`), and orientation. Confirm Context Anchor stays clamped to trigger display.
3. **Input & Accessibility:** Keyboard layout, pointer/touch calibration note (provisional `300 ms` long-press / `8 px` slop), and screen-reader/status-announcement toggle.
4. **Local Profile & Network Check:** Local account/profile creation (no cloud lock-in required) and optional live network check via `smoltcp`/DHCPv4 status before launching Workspace 1.

## 3. Quick Settings & Notifications Boundary

- Quick Settings and Notifications live **outside** Workspace Overview (locked per AURORA v1.3 Section 9 — keep Overview strictly focused on workspace/window organization).
- Quick Settings controls (initial scope): Appearance (`Light`/`Dark`/`High Contrast`), Reduced Motion, Display scale/layout link, Network status (read-only until full network settings exist), and Power (`Reboot`/`Shutdown` via ACPI once wired).
- Must open in a display-local popover pinned to its trigger display, dismissed by `Escape` or outside click/tap.

## 4. Snap Layouts

Window placement presets operating strictly inside the owning display's logical work area (excluding `TOP_STRIP_HEIGHT_PX = 48` logical px):
- **Full / Maximize** (100% work area)
- **Halves** (Left 50% / Right 50%)
- **Quarters** (4 equal quadrants, clamped cleanly to minimum window size)
- **Portrait Stack** (Top 50% / Bottom 50% for portrait displays like `1080×1920`)
- Hot-unplug rule: affected windows clamp to the primary display work area and do **not** automatically jump back on reconnect.

## 5. Global Shortcut Map Reconciliation (Sections 02, 03 & 10)

| Action | Assigned Chord | Source / Policy |
| --- | --- | --- |
| Move focus across workspace strip / previews | `Arrow` keys (`Home` / `End` jump ends) | AURORA v1.3 Sec 2.2 (roving focus; does **not** activate) |
| Move focus between interactive regions | `Tab` / `Shift+Tab` | AURORA v1.3 Sec 2.2 |
| Activate focused workspace or window preview | `Enter` / `Space` | AURORA v1.3 Sec 2.2–2.3 |
| Open Context Anchor menu | `Shift+F10` / Menu key | AURORA v1.3 Sec 2.2–2.3 |
| Move window to another workspace | **No default chord assigned** — use `Shift+F10` → `Move to Workspace` → destination → `Enter` | **LOCKED decision** (matches AURORA v1.3 Sec 2.3; do not assign a competing default chord before input runtime tests) |
| Close topmost layer (submenu → Context Anchor → Overview) | `Escape` | AURORA v1.3 Sec 2.2–2.4 |

*Note:* Future configurable Move Window chords remain optional user-defined bindings only after Sections 02/03/10 runtime input delivery is validated.

## 6. Acceptance Gate (Status per `v0.6.0-baremetal`)

1. [ ] Execute the **26-case Workspace Overview acceptance matrix** (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`) against the real Rust `zero-compositor` + `zero-shell` build. *(Host model tests pass for `KB-01..08`, `MM-01..04`, `DPI-01..04` in `d6bfe65` + `6da0e3e`; `TC-01..07`, `AX-01..03`, and real runtime/hardware cases remain `NOT TESTED`.)*
2. [x] Verify exact `PixelFormat` (RGBX vs BGRX) when wiring `zero_compositor::PixelSink` to GOP `fb.rs` (`900380d`, `BOOT_INFO_VERSION = 3`, fail-closed on `Unknown`).
3. [x] Pass the **bare-metal USB smoke boot gate** on MSI B450M-A PRO MAX II + Ryzen 5 3600 (`f4867c3`, `v0.6.0-baremetal` — `minimal` + interactive PS/2 `IRQ1` OOBE bar smoke). *Full desktop UX (font rasterizer, window manager, `v0.5` pixel migration, `< 50 MB RAM` measurement, cross-vendor Intel test) remains open.*
