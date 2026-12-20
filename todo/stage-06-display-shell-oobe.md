# Stage 6 — Display, Shell & OOBE

Status: **Planned** (design spec v1.3 imported as `PROPOSED`; Visual Lock `PENDING`; runtime implementation `NOT STARTED`).

## Design References
- **Workspace Overview (Section 14, v1.3 — `PROPOSED`):** [`docs/design/aurora-v1.3/AURORA_Workspace_Overview_Interaction_Spec_v1.3.md`](../docs/design/aurora-v1.3/AURORA_Workspace_Overview_Interaction_Spec_v1.3.md)
  - Companion validation mockup pack (`*.png` and `*.svg` referenced in `README_AURORA_Workspace_Input_Display_Validation_v1.3.txt`): static vector mockups (not runtime captures); binary/image assets not yet committed to this repo.
  - Direction: **Spatial Desk** — **B1 Flat Top Workspace Strip**, single global workspace across all displays, **Context Anchor** popover pinned to its trigger display.
  - Interaction contract: roving keyboard focus (arrow keys move focus, `Enter`/`Space` activate, `Shift+F10` opens Context Anchor, `Escape` closes topmost layer), touch fallback without hover dependency (`>= 44x44` logical px provisional), distinct focus/selected/active/hover states, per-display logical scaling (negative origins valid), and hot-unplug clamp to primary without auto-moving windows back on reconnect.
  - Acceptance matrix: **26 test cases** (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`) — all currently `NOT TESTED`.
- **Design Workflow / Agent Skill Repos (verified MIT):**
  - **Build / Design:** [`Pacheche/design-anything`](https://github.com/Pacheche/design-anything) (`v0.7.0`, MIT) — art direction, `DESIGN.md` systems, interface craft, motion, prototyping, and diagrams.
  - **Audit / Refine:** [`Pacheche/unslop-anything`](https://github.com/Pacheche/unslop-anything) (`v0.11.0`, MIT) — evidence-based UI/visual audit to detect generic/AI-looking patterns and verify rendered fixes.
  - External design references (not repos above): Apple Human Interface Guidelines and HarmonyOS design philosophy.
- **Missing / Pending Design Documents (not yet in repo):**
  - `STAGE-06-ui-oobe.md` (covering 4-step OOBE, Quick Settings, Snap Layouts, and `desktop` vs `minimal` profile scope).
  - Global shortcut map reconciliation: **Sections 02, 03, and 10** (required before assigning a default Move Window chord).
- **Color Tokens (`CONTESTED` — pending Visual Lock):**
  - Prior backlog note listed AURORA v1.3 tokens: `#172235`, `#F4F6FA`, `#3979C9`, `#8B7AD1`.
  - The imported v1.3 Workspace Overview spec contains no hex token definitions, and its companion static mockups use a warm neutral/terracotta/sage palette. Reconcile before Visual Lock.

## Engineering Checklist
- [ ] Reconcile final AURORA v1.3 color tokens, typography, and dark/high-contrast theme (**Visual Lock**).
- [ ] Add `STAGE-06-ui-oobe.md` (4-step OOBE, Quick Settings, Snap Layouts) and global shortcut map (Sections 02, 03, 10).
- [ ] Optionally commit companion `*.png`/`*.svg` validation boards under `docs/design/aurora-v1.3/`.
- [ ] Separate `desktop` image profile from `minimal`.
- [ ] Implement `zero-compositor` + `zero-shell` (target `< 50 MB RAM`), keeping Quick Settings and Notifications out of Workspace Overview.
- [ ] Implement 4-step OOBE, Quick Settings, and Snap Layouts.
- [ ] Run Workspace Overview acceptance matrix (`KB-01..08`, `TC-01..07`, `AX-01..03`, `MM-01..04`, `DPI-01..04`) against the real Rust UI build.
- [ ] **Bare-metal gate:** pass USB boot on real hardware before marking Stage 6 complete.
