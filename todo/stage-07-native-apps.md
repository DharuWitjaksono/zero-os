# Stage 7 — Native App Ecosystem
- [ ] `zero-filer`, `zero-term`, `zero-monitor`, `zero-settings` — **NOT STARTED** (audit spesifikasi & dependensi sebelum implementasi; selaras dengan `zero_os_prototype.html`).

## Architecture Foundations (Stage 7a–7c)
- [x] Single `#![no_std]` ABI contract crate (`zero-abi`: `#[repr(C)]`, `protocol_version: u16`, `SyscallNumber`, `AbiError`, `#[repr(transparent)] Rights(u32)`, `HipcHeader`, `ShmHeader`, `SHM_PAGE_SIZE`, `SECTOR_SIZE_512`) — **7a VALIDATED** (`1980c0d`, PR #4), **7c VALIDATED** (`bcd8d87`, PR #8, CI run `51895932401`, 7/7).
- [x] `sm` service lifecycle (`manifest → spawn → heartbeat → revoke → respawn`) — **7b VALIDATED (tested scope)** (`f0bd1d9`, PR #5; runtime `sm_test.rs` `5197256`, PR #7, CI run `51887925506`, 7/7).
- [x] Control vs Data Plane contracts (`hipc` `0x100` / 256B + `shm` 4 KiB page / `ShmHeader` / `object_id == 0` guard) — **VALIDATED** (`1980c0d`, `bcd8d87`).

## Locked `[DEFER]` Items
- [ ] Separate PCI enumeration (`pcid` → `sm`) before isolating non-DMA services in Ring 3.
- [ ] **DMA safety gate:** do not move `ahci`/`nvme`/`virtio-net` to Ring 3 before **IOMMU** (`Intel VT-d` / `AMD-Vi`, Stage 9) is live and verified.
- [ ] `max_restarts → Failed` runtime self-test path in `sm_test.rs`.
- [ ] Bare-metal USB smoke test on pinned Rust `1.101.0` toolchain.
- [ ] `ahci root_cluster < 2` hardening.
