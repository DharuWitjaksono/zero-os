# Stage 6 — Display, Shell & OOBE

Status: **In Progress** (runtime now accepts OOBE option/profile input and completion; AURORA v0.6 tokens and `palette=aurora_v06 ok` smoke/live CI checks are merged on `main` at `717c2e7`. Host model tests cover all 26/26 matrix cases (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`); runtime/hardware acceptance and bare-metal USB boot remain open.)

## Design References
- **Workspace Overview (Section 14, v1.3 — `PROPOSED`):** [`docs/design/aurora-v1.3/AURORA_Workspace_Overview_Interaction_Spec_v1.3.md`](../docs/design/aurora-v1.3/AURORA_Workspace_Overview_Interaction_Spec_v1.3.md)
  - Companion validation mockup pack (`*.png` and `*.svg` referenced in `README_AURORA_Workspace_Input_Display_Validation_v1.3.txt`): static vector mockups (not runtime captures); binary/image assets not yet committed to this repo.
  - Direction: **Spatial Desk** — **B1 Flat Top Workspace Strip**, single global workspace across all displays, **Context Anchor** popover pinned to its trigger display.
  - Interaction contract: roving keyboard focus (arrow keys move focus, `Enter`/`Space` activate, `Shift+F10` opens Context Anchor, `Escape` closes topmost layer), touch fallback without hover dependency (`>= 44x44` logical px provisional), distinct focus/selected/active/hover states, per-display logical scaling (negative origins valid), and hot-unplug clamp to primary without auto-moving windows back on reconnect.
  - Acceptance matrix: **26 test cases** (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`) — host model tests complete for all **26/26** in `crates/zero-shell/src/acceptance.rs`; all runtime/hardware cases (touch hardware, screen-reader output, real display hotplug, DPI rasterization) remain `NOT TESTED`.
- **Design Workflow / Agent Skill Repos (verified MIT):**
  - **Build / Design:** [`Pacheche/design-anything`](https://github.com/Pacheche/design-anything) (`v0.7.0`, MIT) — art direction, `DESIGN.md` systems, interface craft, motion, prototyping, and diagrams.
  - **Audit / Refine:** [`Pacheche/unslop-anything`](https://github.com/Pacheche/unslop-anything) (`v0.11.0`, MIT) — evidence-based UI/visual audit to detect generic/AI-looking patterns and verify rendered fixes.
  - External design references (not repos above): Apple Human Interface Guidelines and HarmonyOS design philosophy.
- **Visual Lock & UI/OOBE Docs (added):**
  - [`DESIGN.md`](../DESIGN.md): **LOCKED** palette family (**Warm Neutral / Terracotta / Sage**; supersedes old `#172235`/`#F4F6FA`/`#3979C9`/`#8B7AD1` backlog note). Exact hex values marked `PROVISIONAL` until `.svg` sources from `AURORA_Workspace_Input_Display_Validation_v1.3.zip` are committed.
  - [`docs/design/aurora-v1.3/STAGE-06-ui-oobe.md`](../docs/design/aurora-v1.3/STAGE-06-ui-oobe.md): `desktop` vs `minimal` profile scope, 4-step OOBE, Quick Settings boundary, Snap Layouts, and Global Shortcut Map (**no default Move Window chord** — `Shift+F10` → `Move to Workspace` only).

## Engineering Checklist
- [x] Reconcile final AURORA v1.3 color palette family (**Visual Lock** in `DESIGN.md`: Warm Neutral / Terracotta / Sage; provisional hexes pending `.svg` check).
- [x] Add `STAGE-06-ui-oobe.md` (4-step OOBE, Quick Settings, Snap Layouts) and global shortcut map (Sections 02, 03, 10 — no default Move Window chord).
- [ ] Optionally commit companion `*.png`/`*.svg` validation boards under `docs/design/aurora-v1.3/` and diff final SVG hex tokens against `DESIGN.md`.
- [x] Separate `desktop` image profile from `minimal` (Cargo features in `zero-kernel`).
- [ ] Implement `zero-compositor` + `zero-shell` (target `< 50 MB RAM`), keeping Quick Settings and Notifications out of Workspace Overview. *(GOP smoke boot validated in `d74611b` / `50754445509`; Quick Settings boundary model added in `52e9e23`)*
- [x] Add `#![no_std]` host-tested state models for 4-step OOBE (`ce36f66`, run `50759128513`), Snap Layouts / Quick Settings (`52e9e23`, run `50759743444`), and PS/2 Scancode Set 1 decoder (`4c8b199`, run `50774395006`). *(4-step OOBE card wired into `fb::paint_desktop_shell()` in `4499f7c` / `50760966198`; PS/2 IRQ1 `0x21` ring buffer wired under `desktop` in `557afd8` / `50791680094`, `completed / success`)*
- [ ] Run Workspace Overview acceptance matrix (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`) against the real Rust UI build. *(Host model tests complete for all 26/26 in `crates/zero-shell/src/acceptance.rs`; all hardware/runtime cases remain `NOT TESTED`)*
- [ ] **Bare-metal gate:** pass USB boot on real hardware before marking Stage 6 complete.
