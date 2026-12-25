# Stage 6 — Display, Shell & OOBE

Status: **Smoke Gate CLOSED (`v0.6.0-baremetal`, `f4867c3`) — Full Desktop UX Open** (`DESIGN.md` locked to **AURORA v0.5**; GOP smoke boot, `zero-shell` `#![no_std]` models, and MSI bare-metal PS/2 `IRQ1` OOBE bar smoke validated; live `fb.rs` `v0.5` palette migration, font rasterizer, window manager, `TC-01..07`, `AX-01..03`, and `< 50 MB RAM` measurement remain open).

## Design References
- **Visual System Lock (`AURORA v0.5` — active authority):** [`DESIGN.md`](../DESIGN.md) (`2f26874` — 50% Apple × 50% HarmonyOS, 3-layer firewall, Windows 11 `OUT OF PILLAR`, **supersedes** the `v1.3` Warm Neutral / Terracotta / Sage palette). *Runtime note:* `kernel/zero-kernel/src/fb.rs` (`default_shell_theme()`), `crates/zero-shell/src/oobe.rs` test theme, and `scripts/qemu-boot-test.sh` marker `palette=warm_neutral ok` still use the historical `v1.3` (`v0.6.0-baremetal`) tokens pending a migration PR.
- **Workspace Overview Interaction Contract (Section 14, v1.3 — interaction/layout/shortcut reference):** [`docs/design/aurora-v1.3/AURORA_Workspace_Overview_Interaction_Spec_v1.3.md`](../docs/design/aurora-v1.3/AURORA_Workspace_Overview_Interaction_Spec_v1.3.md)
  - Companion validation mockup pack (`*.png` and `*.svg` referenced in `README_AURORA_Workspace_Input_Display_Validation_v1.3.txt`): static vector mockups (not runtime captures); binary/image assets not yet committed to this repo.
  - Direction: **Spatial Desk** — **B1 Flat Top Workspace Strip**, single global workspace across all displays, **Context Anchor** popover pinned to its trigger display.
  - Interaction contract: roving keyboard focus (arrow keys move focus, `Enter`/`Space` activate, `Shift+F10` opens Context Anchor, `Escape` closes topmost layer), touch fallback without hover dependency (`>= 44x44` logical px provisional), distinct focus/selected/active/hover states, per-display logical scaling (negative origins valid), and hot-unplug clamp to primary without auto-moving windows back on reconnect.
  - Acceptance matrix: **26 test cases** (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`) — host model tests added for `KB-01..08`, `MM-01..04`, and `DPI-01..04` (`d6bfe65` + `6da0e3e`); `TC-01..07`, `AX-01..03`, and all runtime/hardware cases remain `NOT TESTED`.
- **UI/OOBE Scope & Shortcut Policy:** [`docs/design/aurora-v1.3/STAGE-06-ui-oobe.md`](../docs/design/aurora-v1.3/STAGE-06-ui-oobe.md): `desktop` vs `minimal` profile scope, 4-step OOBE, Quick Settings boundary, Snap Layouts, and Global Shortcut Map (**no default Move Window chord** — `Shift+F10` → `Move to Workspace` only).
- **Design Workflow / Agent Skill Repos (verified MIT):**
  - **Build / Design:** [`Pacheche/design-anything`](https://github.com/Pacheche/design-anything) (`v0.7.0`, MIT)
  - **Audit / Refine:** [`Pacheche/unslop-anything`](https://github.com/Pacheche/unslop-anything) (`v0.11.0`, MIT)

## Engineering Checklist
- [x] Supersede historical `v1.3` palette with **AURORA v0.5 Visual Lock** in [`DESIGN.md`](../DESIGN.md) (`2f26874`).
- [ ] Migrate runtime `fb.rs` (`default_shell_theme()`), `crates/zero-shell/src/oobe.rs` test theme, and `scripts/qemu-boot-test.sh` serial marker from historical `v1.3` (`warm_neutral`) to `AURORA v0.5` tokens (with fresh visual check).
- [x] Add `STAGE-06-ui-oobe.md` (4-step OOBE, Quick Settings, Snap Layouts) and global shortcut map (Sections 02, 03, 10 — no default Move Window chord).
- [ ] Optionally commit SVG/PNG icon & layout master assets and font rasterizer metrics (`DESIGN.md` `PENDING`).
- [x] Separate `desktop` image profile from `minimal` (Cargo features in `zero-kernel`).
- [ ] Implement full `zero-compositor` + `zero-shell` desktop runtime (font rasterizer, window manager, Quick Settings/Snap runtime, `< 50 MB RAM` measurement), keeping Quick Settings and Notifications out of Workspace Overview. *(GOP smoke boot validated in `d74611b` / `50754445509`; Quick Settings boundary model added in `52e9e23`)*
- [x] Add `#![no_std]` host-tested state models for 4-step OOBE (`ce36f66`, run `50759128513`), Snap Layouts / Quick Settings (`52e9e23`, run `50759743444`), and PS/2 Scancode Set 1 decoder (`4c8b199`, run `50774395006`). *(4-step OOBE card wired into `fb::paint_desktop_shell()` in `4499f7c` / `50760966198`; PS/2 IRQ1 `0x21` ring buffer wired under `desktop` in `557afd8` / `50791680094`)*
- [ ] Run Workspace Overview acceptance matrix (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`) against the real Rust UI build. *(Host model tests complete for `KB-01..08`, `MM-01..04`, and `DPI-01..04` in `d6bfe65` / `50759432588` + `6da0e3e` / `50765507425`; `TC-01..07`, `AX-01..03` & all hardware/runtime cases remain `NOT TESTED`)*
- [x] **Bare-metal MSI smoke gate:** `v0.6.0-baremetal` (`f4867c3`, CI `50888061105`) verified `09 MINIMAL OK` + interactive PS/2 `IRQ1` OOBE progress-bar loop on MSI B450M-A PRO MAX II + Ryzen 5 3600 + LG TV (`IMG_7870.MOV`; `04d TMR` count `UNKNOWN`, `06 AHCI` `SKIPPED`). *Cross-vendor Intel (Lenovo 300e Gen 1) & full desktop UAT remain open.*
