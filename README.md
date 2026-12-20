# ZERO OS (RG-01 Skeleton v0.4.3)

Fondasi awal **ZERO OS** (Horizon-Style 100% Rust Microkernel, Blueprint v0.5.2).

## Prasyarat Lokal
- Rust toolchain (`rustup` akan membaca `rust-toolchain.toml` v1.83.0)
- `qemu-system-x86_64`, `ovmf` (4MB di Ubuntu 24.04), `zstd`, dan `python3`

## Langkah Pertama (Uji RG-01)
`Cargo.lock` sudah disertakan dalam repository. Jalankan:
```bash
cargo test --locked -p elf64
QEMU_CPUS=1 QEMU_MEM=1024M bash ./scripts/qemu-boot-test.sh
```
