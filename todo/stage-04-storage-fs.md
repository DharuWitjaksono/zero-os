# Tahap 4 — Storage & Filesystem
- [x] Parser tabel statis ACPI (`crates/acpi`: `RSDP` v1/v2 → `XSDT` → `MADT`, `MCFG`, `FADT`) + *self-test* boot (CI run `50611828602`, commit `de82398`).
- [x] Kontrak *shared memory* / bulk IPC > 256 B (`crates/shm`, 4 KiB VMO *page-aligned*, sektor 512 B — CI run `50636377016`, commit `242a82f`, *Ring 0 self-test*).
- [ ] Scanner PCIe ECAM (`0xe0000000`) & deteksi kontroler AHCI/NVMe (`crates/pci`, menunggu CI hijau).
- [ ] Filesystem *read-only* (referensi `rust-fatfs`) di QEMU (`readonly=on`).
- [ ] `[DEFER]` AML bytecode interpreter penuh, RedoxFS komplit, journaling/write-back cache, sleep ACPI (`S3`/`S0ix`), dan tulis ke drive fisik SATA/NVMe.
