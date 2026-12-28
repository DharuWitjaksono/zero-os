# Stage 5 — Networking and Drivers

**Status:** VALIDATED within the Ring 0 / QEMU test scope described below. This is not evidence that the network driver has moved to user space or that DMA is isolated for Ring 3.

## Implemented and tested

- VirtIO-net legacy PCI I/O BAR0 probe and RX/TX LegacyVirtQueue setup in QEMU.
- PCI bus mastering and queue operations with the required volatile accesses and fences.
- Raw ARP and ICMP Echo over the QEMU network.
- no_std smoltcp 0.12.0 phy::Device adapter for ARP, IPv4, and ICMPv4.
- DHCPv4 lease acquisition in QEMU.
- TCP three-way handshake and echo through QEMU guestfwd.

Historical CI runs: 50671785821, 50673108408, 50674115702, 50675628362, 50676500941, 50678276953, and 50680181935. The consolidated stage status is maintained in the [Master Blueprint](../docs/MASTER_BLUEPRINT_v2.5.md).

## Deferred / not validated

- Bare-metal NIC support and hardware compatibility testing.
- DNS and TLS.
- Intel VT-d / AMD-Vi IOMMU implementation and validation.
- Moving VirtIO or network DMA ownership into Ring 3.
- Production network hardening beyond the QEMU test topology.

## Scope boundary

The completed network path is a Ring 0/QEMU implementation. Do not describe it as a user-space network stack. DMA-capable network paths remain in Ring 0 until the Stage 9 IOMMU gate is implemented and validated.
