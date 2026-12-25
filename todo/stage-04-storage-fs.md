# Stage 4 — Storage & Filesystem
- [x] Static ACPI table parser (`crates/acpi`: `RSDP` v1/v2 → `XSDT` → `MADT`, `MCFG`, `FADT`) + boot self-test (CI run `50611828602`, commit `de82398`).
- [x] Shared memory / bulk IPC > 256 B contract (`crates/shm`, page-aligned 4 KiB VMO, 512 B sectors — CI run `50636377016`, commit `242a82f`, Ring 0 self-test).
- [x] PCIe ECAM scanner (`0xe0000000`) & AHCI/NVMe controller detection (`crates/pci`, `00:1f.2` `0x8086:0x2922` `abar=0x810c4000`, CI run `50639764977`, commit `48999bd`).
- [x] Read-only filesystem path on QEMU (`crates/ahci` DMA `0x25` + MBR/BPB + `EFI` root dir lookup, FAT16 `fat32=false efi_dir=true`, CI run `50642746526`, commit `3600fd7`).
- [ ] `[DEFER]` Full AML bytecode interpreter, complete RedoxFS, journaling/write-back cache, ACPI sleep (`S3`/`S0ix`), and physical SATA/NVMe writes.
- [ ] `[GATE: Stage 7a]` Move `ahci`/`nvme` out of Ring 0 `< 4 GiB` identity-mapped DMA only after **AMD-Vi / Intel VT-d IOMMU** is live. *(Bare-metal `06 AHCI` on MSI Rig remains `SKIPPED` under the read-only safety lock protecting Windows on Adata SU650 256GB.)*
