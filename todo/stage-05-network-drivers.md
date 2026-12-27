# Stage 5 — Network & Drivers

**Status:** **VALIDATED (Ring 0 / QEMU)** untuk VirtIO-net dan fungsi jaringan yang dirinci di bawah. Ini bukan bukti bahwa driver telah dipindahkan ke user space atau aman untuk DMA Ring 3.

## Completed

- [x] VirtIO-net legacy PCI I/O BAR0 probe dan setup RX/TX `LegacyVirtQueue` pada QEMU.
- [x] PCI bus mastering dan operasi queue dengan akses volatile/fence yang sesuai.
- [x] Raw ARP dan ICMP Echo pada jaringan QEMU.
- [x] Adapter `smoltcp = 0.12.0` `no_std` (`phy::Device`) untuk ARP/IPv4/ICMPv4.
- [x] DHCPv4 lease pada jaringan QEMU.
- [x] TCP three-way handshake dan echo melalui QEMU `guestfwd`.

**CI evidence:** runs `50671785821`, `50673108408`, `50674115702`, `50675628362`, `50676500941`, `50678276953`, and `50680181935` (QEMU `-smp 1/2/4`, 7/7 jobs). The consolidated stage status is recorded in [Master Blueprint v2.4](../docs/MASTER_BLUEPRINT_v2.4.md).

## Deferred / not validated

- [ ] Bare-metal NIC support and hardware compatibility testing.
- [ ] DNS and TLS.
- [ ] IOMMU setup and validation (Intel VT-d / AMD-Vi).
- [ ] Moving VirtIO/network DMA ownership or driver execution into Ring 3. DMA-capable drivers remain in Ring 0 until the Stage 9 IOMMU gate is implemented and validated.
- [ ] Production network hardening beyond the QEMU test topology.

## Scope note

The completed network path is currently a Ring 0/QEMU implementation. Do not describe it as a user-space network stack. `smoltcp` is integrated in the tested kernel-side path; user-space driver isolation is a later milestone.
