# ZERO OS Modular Backlog (`todo/`)

Organized by domain-scoped subsystem stages. **Blueprint v0.5.2** (architecture), [`MASTER_PLAN_v1.1.md`](../docs/MASTER_PLAN_v1.1.md) (roadmap), [`DESIGN.md`](../DESIGN.md) (**AURORA v0.5** visual lock), and the **Stage 8 Compatibility Layer** strategy are **LOCKED**.

| Stage | File | Status |
| --- | --- | --- |
| Stage 1 | `../docs/research-gates/RG-01.md` | **VALIDATED** (run `50600584609`) |
| Stage 2 | `stage-02-memory-sched.md` | **VALIDATED (Ring 0)** (run `50608128534`) |
| Stage 3 | `stage-03-ipc-capability.md` | **VALIDATED (Ring 0)** (run `50611060540`) |
| Stage 4 | `stage-04-storage-fs.md` | **VALIDATED (RO / QEMU)** (runs `50611828602`–`50642746526`; bare-metal `SKIPPED` safety lock) |
| Stage 5 | `stage-05-network-drivers.md` | **VALIDATED (Ring 0 / QEMU)** (run `50680181935`; Ring 3 blocked on IOMMU) |
| Stage 6 | `stage-06-display-shell-oobe.md` | **Smoke Gate CLOSED (`v0.6.0-baremetal`)** — full runtime UX / `v0.5` pixel migration / `TC-01..07` / `AX-01..03` open |
| Stage 7 | `stage-07-native-apps.md` | **In Progress (`Stage 7a`)** — standalone `zero-abi` done (`c04e267`); lifecycle/caps/IOMMU & `7b` pending |
| Stage 8 | `stage-08-win-compat-locked.md` | Planned (**LOCKED**, `[DEFER]` until `7a` complete) |
