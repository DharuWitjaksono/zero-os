# Stage 5 — Network & Drivers
- [x] **Ring 0 / QEMU** legacy PCI I/O `virtio-net` driver (`crates/virtio-net`, `00:02.0` `0x1AF4:0x1000`, volatile/fenced RX/TX `LegacyVirtQueue` `Q=256`, raw ARP + ICMP Echo) — CI `-smp 1/2/4` validated (runs `50671785821`–`50680181935`).
- [x] **Ring 0 / QEMU** `smoltcp =0.12.0` `no_std` integration (`VirtioNetDevice`, live ARP/IPv4/ICMPv4, DHCPv4 lease, TCP 3-way handshake + echo via `guestfwd=tcp:10.0.2.100:7777-cmd:cat`) — CI validated (run `50680181935`).
- [ ] `[BLOCKED on Stage 7a IOMMU]` Port `virtio-net` / DMA drivers from Ring 0 (`< 4 GiB` identity-mapped RAM) into **user space (Ring 3)** after AMD-Vi (`IVRS`) / Intel VT-d IOMMU isolation is live and verified.
- [ ] `[PENDING]` Bare-metal NIC drivers, DNS, and TLS.
