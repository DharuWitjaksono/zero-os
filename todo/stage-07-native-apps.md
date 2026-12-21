# Stage 7 — Native App Ecosystem
- [ ] `zero-filer`, `zero-term`, `zero-monitor`, `zero-settings` (aligned with `zero_os_prototype.html` prototype).

## Deferred Architecture Foundations (`[DEFER: Stage 7]`)
- [ ] Single `#![no_std]` ABI contract crate (`zero-abi`: `#[repr(C)]`, `protocol_version: u16`, syscall numbers, error codes, capability rights).
- [ ] `sm` service lifecycle (`manifest → spawn → heartbeat → revoke → respawn`) + separate PCI enumeration (`pcid` → `sm`) before isolating non-DMA services in Ring 3.
- [ ] Control vs Data Plane split: `hipc` (`0x100` / 256B) for lightweight events/IPC; `shm` ring buffers for compositor frames, disk sectors, and network packets.
- [ ] **DMA safety gate:** do not move `ahci`/`nvme`/`virtio-net` to Ring 3 before **IOMMU** (`Intel VT-d` / `AMD-Vi`) is live and verified.
