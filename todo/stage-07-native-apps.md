# Stage 7 — Native App Ecosystem
- [x] `zero-monitor` — **VALIDATED (runtime self-test)** (`a1b3066` PR #11 CI `51902095156`; runtime `1280aa7` PR #12 CI `51903172796` 7/7, `MONITOR: cpus=1/1` & `4/4 services=1 used_pct=0 ro_reject=true ok`).
- [x] `zero-term` — **VALIDATED (capability-gated runtime self-test)** (`60cd15d` PR #13 CI `51905093123`; runtime `76779ef` PR #14 CI `51907419490` 7/7, `TERM: lines=1 echo=ok cap_ro_reject=true ctrl_reject=true ok` di `1cpu-1024M` & `4cpu-2048M`).
- [x] `zero-settings` — **VALIDATED (capability-gated runtime self-test)** (PR #17 squash `fa066221feed314ac990e654380f36cefea8f10f`, CI `51913973715` 7/7; marker `SETTINGS: roundtrip=ok ro_reject=true bad_val_reject=true unknown_key_reject=true appearance=2 high_contrast=1 reduced_motion=1 ok` di `1cpu-1024M` dan `4cpu-2048M`).
- [x] `zero-filer` (RO) — **VALIDATED (RO contract + in-memory fixture + runtime self-test)** (`5b17dda` PR #19; runtime `88b5d60` PR #20, CI `51945999542` 7/7; marker `FILER: list=ok stat=ok read=ok traversal_reject=true ro_reject=true oob_reject=true not_found_reject=true ok` di `1cpu-1024M` & `4cpu-2048M`; `SHM`/`FAT32`/`AHCI` & write `[DEFER]`; `ahci` tetap Ring 0 sampai Stage 9 IOMMU `AMD-Vi`/`Intel VT-d` aktif & tervalidasi).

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
