# ZERO OS

Fondasi **ZERO OS** (100% Rust *clean-room* microkernel, **Blueprint v0.5.2**). Arsitektur inti dan strategi *Compatibility Layer* (Tahap 8) berstatus **TERKUNCI**.

## Prasyarat Lokal
- Rust toolchain (`rustup` membaca `rust-toolchain.toml`, pinned `1.83.0`)
- `qemu-system-x86_64`, `ovmf` (4MB), `zstd`, dan `python3`

## Perintah Verifikasi Workspace
```bash
cargo fmt --all -- --check
cargo test --locked -p elf64 -p pmm -p vmm -p arch -p sched -p cap -p hipc -p sm -p acpi -p shm
cargo clippy --locked -p boot-info -p elf64 -p pmm -p vmm -p arch -p sched -p cap -p hipc -p sm -p acpi -p shm -- -D warnings
cargo clippy --locked -p uefi-loader --target x86_64-unknown-uefi -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,test-panic" -- -D warnings
QEMU_CPUS=1 QEMU_MEM=1024M bash ./scripts/qemu-boot-test.sh
```

Kebijakan lisensi & sumber dependensi dikunci di `deny.toml` (`cargo deny check licenses sources`).

## Status Tahap (Jujur & Terverifikasi CI)

| Tahap | Cakupan | Status Real Saat Ini |
| --- | --- | --- |
| Tahap 1 (`RG-01`) | UEFI bootloader + loader ELF64 + handoff `BootInfo` + `isa-debug-exit` + tes negatif | **VALIDATED di QEMU+OVMF 4MB** (run `50600584609`, 7/7) |
| Tahap 2 | `pmm`, `vmm` (4 GiB identity + higher-half + `CR3`), `EFER.NXE`/`CR0.WP` (`RX`/`RO+NX`/`RW+NX`), `arch` (GDT/TSS/IDT/PIC/PIT), `sched` round-robin | **VALIDATED Ring 0 di QEMU** (run `50608128534`, 7/7) — *belum multi-core spinlock/TLB shootdown* |
| Tahap 3 | `cap` (*Object–Handle–Rights*), `hipc` TLS `0x100`, `sm` minimal | **VALIDATED Ring 0 *self-test* di QEMU** (run `50611060540`, 7/7) — *belum isolasi Ring 3* |
| Tahap 4 (Berjalan) | `acpi` statis (`RSDP`/`XSDT`/`MADT`/`MCFG`/`FADT`) membaca firmware QEMU asli + `shm` 4 KiB VMO *bulk IPC* > 256 B | **IN PROGRESS** (run `50611828602` & `50636377016`, 7/7) — `acpi` membaca tabel firmware nyata; `shm` masih *self-test* Ring 0 (belum *page-table* Ring 3). Berikutnya: scanner PCIe ECAM + FAT32 `readonly=on`. |

## Lisensi
MIT — lihat file [`LICENSE`](LICENSE).
