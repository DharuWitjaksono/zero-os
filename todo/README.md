# ZERO OS Modular Backlog (`todo/`)

Organized by domain-scoped subsystem stages. **Blueprint v0.5.2** (100% Rust, clean-room microkernel) and the **Stage 8 Compatibility Layer** strategy are **LOCKED**.

| Stage | File | Status |
| --- | --- | --- |
| Stage 1 | `../docs/research-gates/RG-01.md` | **VALIDATED** (run `50600584609`) |
| Stage 2 | `stage-02-memory-sched.md` | **VALIDATED** (run `50608128534`) |
| Stage 3 | `stage-03-ipc-capability.md` | **VALIDATED** (run `50611060540`) |
| Stage 4 | `stage-04-storage-fs.md` | **VALIDATED (RO)** (runs `50611828602`–`50642746526`) |
| Stage 5 | `stage-05-network-drivers.md` | **VALIDATED (Ring 0 / QEMU)** — bare-metal NIC, DNS/TLS, and IOMMU isolation remain open |
| Stage 6 | `stage-06-display-shell-oobe.md` | **VALIDATED** (bare-metal boot/OOBE scope, `d20e874`, `v0.6.1-baremetal`); touch/a11y/hotplug/DPI `[DEFER]`; full runtime UX remains open |
| Stage 7 | `stage-07-native-apps.md` | **PARTIAL** — 7a **VALIDATED** (`1980c0d`, `zero-abi` ↔ `hipc`); 7b host contract **VALIDATED** (`f0bd1d9`, PR #5, CI 7/7), runtime `sm_test.rs` pending; native apps `[DEFER]` |
| Stage 8 | `stage-08-win-compat-locked.md` | Planned (**LOCKED**) |
