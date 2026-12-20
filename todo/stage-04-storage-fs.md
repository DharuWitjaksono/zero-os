# Tahap 4 — Storage & Filesystem
- [x] Parser tabel statis ACPI (`crates/acpi`: `RSDP` v1/v2 → `XSDT` → `MADT`, `MCFG`, `FADT`) + *self-test* boot (CI run `50611828602`, commit `de82398`).
- [x] Kontrak *shared memory* / bulk IPC > 256 B (`crates/shm`, 4 KiB VMO *page-aligned*, sektor 512 B — CI run `50636377016`, commit `242a82f`, *Ring 0 self-test*).
- [x] Scanner PCIe ECAM (`0xe0000000`) & deteksi kontroler AHCI/NVMe (`crates/pci`, `00:1f.2` `0x8086:0x2922` `abar=0x810c4000`, CI run `50639764977`, commit `48999bd`).
- [x] Filesystem *read-only* di QEMU (`crates/ahci` DMA `0x25` + MBR/BPB + lookup *root dir* `EFI`, FAT16 `fat32=false efi_dir=true`, CI run `50642746526`, commit `3600fd7`).
- [ ] `[DEFER]` AML bytecode interpreter penuh, RedoxFS komplit, journaling/write-back cache, sleep ACPI (`S3`/`S0ix`), dan tulis ke drive fisik SATA/NVMe.
