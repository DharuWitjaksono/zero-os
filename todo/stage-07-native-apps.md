# Stage 7 — System Foundation (`7a`) & Native App Ecosystem (`7b`)

## Stage 7a — System Foundation (**In Progress**)
- [x] Single `#![no_std]` ABI contract crate (`crates/zero-abi`: `#[repr(C)]`, `protocol_version: u16`, `#![forbid(unsafe_code)]`, 5/5 host tests — commit `c04e267`, CI run `50945079049`).
- [ ] Wire `crates/zero-abi` into `zero-kernel`, `crates/hipc`, and `crates/shm` (fail-closed version/header validation).
- [ ] `sm` service lifecycle (`manifest → spawn → heartbeat → revoke → respawn`) + separate PCI enumeration (`pcid` → `sm`) before isolating non-DMA services in Ring 3.
- [ ] Lift hardware caps: `percpu::MAX_CPUS` / `acpi::MAX_LOCAL_APICS` (`8 → 16`, unlocking Ryzen 5 3600 12T) and `DIRECT_MAP_BYTES` / `BitmapPmm` (`> 4 GiB`, unlocking 16 GB DDR4).
- [ ] Control vs Data Plane split: `hipc` (`0x100` / 256B) for lightweight events/IPC; `shm` ring buffers for compositor frames, disk sectors, and network packets.
- [ ] **DMA safety gate (HARD GATE):** do not move `ahci`/`nvme`/`virtio-net` to Ring 3 before **IOMMU** (`AMD-Vi` via ACPI `IVRS` / `Intel VT-d` via `DMAR`) is live and verified.

## Stage 7b — Native Apps & Desktop UX (`[DEFER]` until `7a` & Stage 6 runtime UX solid)
- [ ] `zero-filer`, `zero-term`, `zero-monitor`, `zero-settings` (aligned with `DESIGN.md` `AURORA v0.5`).
