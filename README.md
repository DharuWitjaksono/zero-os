# ZERO OS

Fondasi **ZERO OS** (100% Rust *clean-room* microkernel, **Blueprint v0.5.2**). Arsitektur inti dan strategi *Compatibility Layer* (Tahap 8) berstatus **TERKUNCI**.

## Prasyarat Lokal
- Rust toolchain (`rustup` membaca `rust-toolchain.toml`, pinned `1.83.0`)
- `qemu-system-x86_64`, `ovmf` (4MB), `zstd`, dan `python3`

## Perintah Verifikasi Workspace
```bash
cargo fmt --all -- --check
cargo test --locked -p elf64 -p pmm -p vmm -p arch -p sched -p cap -p hipc -p sm -p acpi -p shm -p pci -p ahci
cargo clippy --locked -p boot-info -p elf64 -p pmm -p vmm -p arch -p sched -p cap -p hipc -p sm -p acpi -p shm -p pci -p ahci -- -D warnings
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
| Tahap 2 | `pmm`, `vmm` (4 GiB identity + higher-half + `CR3`), `EFER.NXE`/`CR0.WP` (`RX`/`RO+NX`/`RW+NX`), `arch` (GDT/TSS/IDT/PIC/PIT), `sched` round-robin | **VALIDATED Ring 0 di QEMU** (run `50608128534`, 7/7) — *belum multi-core AP bring-up / TLB shootdown* |
| Tahap 3 | `cap` (*Object–Handle–Rights*), `hipc` TLS `0x100`, `sm` minimal | **VALIDATED Ring 0 *self-test* di QEMU** (run `50611060540`, 7/7) |
| Tahap 4 | `acpi` statis (`RSDP`/`XSDT`/`MADT`/`MCFG`/`FADT`), `shm` 4 KiB VMO, `pci` ECAM Bus 0 (`00:1f.2` `0x8086:0x2922`), `ahci` DMA *read-only* `0x25` + MBR/BPB + lookup *root dir* `EFI` | **VALIDATED di QEMU** (runs `50611828602`, `50636377016`, `50639764977`, `50641918570`, `50642746526`, 7/7) — *read-only FAT16/FAT32, belum tulis ke disk* |
| Isolasi Ring 3 (Awal) | GDT DPL=3 (`0x2B`/`0x33`), `IA32_STAR`/`LSTAR`/`FMASK`, `syscall`/`sysretq` (`0xa5a5`), `PML4[1]` terpisah + `#PF` vec=14 `err=0x5` baca kernel ditolak MMU | **VALIDATED di QEMU** (run `50643619734`, 7/7) — *belum per-process `CR3` penuh* |
| Framebuffer Fallback | GOP linear framebuffer writer (`fb.rs`, *volatile* MMIO) untuk status boot & banner panic *bare-metal* | **IN PROGRESS** — menunggu CI hijau |

## Lisensi
MIT — lihat file [`LICENSE`](LICENSE).
