# ZERO OS Modular Backlog (`todo/`)

Organized by domain-scoped subsystem stages. **Blueprint v0.5.2** (100% Rust, clean-room microkernel) and the **Stage 8 Compatibility Layer** strategy are **LOCKED**.

**Current consolidated status authority:** [`docs/MASTER_BLUEPRINT_v2.4.md`](../docs/MASTER_BLUEPRINT_v2.4.md). Stage 8a is VALIDATED; Stage 8b has a docs-only SPEC DRAFT specification merged through PR #26 (`main @ 3de8c84`), but no loader implementation; Stage 8c remains LOCKED.

| Stage | File | Status |
| --- | --- | --- |
| Stage 1 | `../docs/research-gates/RG-01.md` | **VALIDATED** (run `50600584609`) |
| Stage 2 | `stage-02-memory-sched.md` | **VALIDATED** (run `50608128534`) |
| Stage 3 | `stage-03-ipc-capability.md` | **VALIDATED** (run `50611060540`) |
| Stage 4 | `stage-04-storage-fs.md` | **VALIDATED (RO)** (runs `50611828602`–`50642746526`) |
| Stage 5 | `stage-05-network-drivers.md` | **VALIDATED (Ring 0 / QEMU)** — bare-metal NIC, DNS/TLS, and IOMMU isolation remain open |
| Stage 6 | `stage-06-display-shell-oobe.md` | **VALIDATED** (bare-metal boot/OOBE scope, `d20e874`, `v0.6.1-baremetal`); touch/a11y/hotplug/DPI `[DEFER]`; full runtime UX remains open |
| Stage 7 | `stage-07-native-apps.md` | **7a-7d VALIDATED (4/4 native apps)** - baseline `main` `bb6c91c` (CI `#174`, 7/7); `[DEFER]` items remain locked |
| Stage 8 | `stage-08-win-compat-locked.md` | **8a VALIDATED** (`zero-pe` parser + kernel self-test; `main @ cf030bd`, CI `#184` 7/7); **8b SPEC DRAFT** (specification merged docs-only via PR #26, `main @ 3de8c84`; loader implementation absent); **8c LOCKED** |
