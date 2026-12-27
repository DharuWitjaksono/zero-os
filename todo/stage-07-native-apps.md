# Stage 7 — Native App Ecosystem

**Status:** **VALIDATED (7a–7d; 4/4 native apps)** within the CI/QEMU test scope recorded below. The completion status does not remove the explicitly locked `DEFER` items.

## Stage 7d — Native apps

- [x] `zero-monitor` — **VALIDATED (runtime self-test)** (PR #11/#12; marker `MONITOR: ... ok`).
- [x] `zero-term` — **VALIDATED (capability-gated runtime self-test)** (PR #13/#14; marker `TERM: ... ok`).
- [x] `zero-settings` — **VALIDATED (capability-gated runtime self-test)** (PR #16/#17; marker `SETTINGS: ... ok`).
- [x] `zero-filer` (RO) — **VALIDATED (RO contract + in-memory fixture + runtime self-test)** (PR #19/#20; marker `FILER: list=ok stat=ok read=ok ... ok`).

The four app self-tests were exercised in QEMU profiles `1cpu-1024M` and `4cpu-2048M`. `zero-filer` is still limited to an in-memory read-only fixture; this does not establish FAT32/AHCI/SHM integration or write support. See the [Stage 7d specification](../docs/stage-07d-native-apps-spec.md) for the per-app contract.

## Architecture foundations — Stage 7a–7c

- [x] **7a — `zero-abi`:** versioned `#![no_std]` ABI contract and integration with HIPC.
- [x] **7b — `sm` lifecycle:** manifest, spawn, heartbeat, revoke, and respawn within the tested lifecycle scope.
- [x] **7c — Rights / SHM / syscall contract:** canonical `Rights(u32)`, SHM contract and guards, `SyscallNumber`, and kernel dispatch.

## Locked `DEFER` items

- [ ] Separate PCI enumeration (`pcid` → `sm`) before further non-DMA service isolation.
- [ ] **DMA safety gate:** keep `ahci`, `nvme`, and `virtio-net` in Ring 0 until IOMMU (Intel VT-d / AMD-Vi, Stage 9) is active and validated.
- [ ] `max_restarts → Failed` runtime self-test path in `sm_test.rs`.
- [ ] Bare-metal USB smoke test on the pinned Rust `1.101.0` toolchain.
- [ ] `ahci root_cluster < 2` hardening.
