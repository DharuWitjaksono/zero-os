# Kontrak Disiplin Verifikasi ZERO OS

Dokumen ini mengunci 3 aturan verifikasi wajib bagi seluruh pengembangan modul inti **ZERO OS** (mulai Tahap 2 ke atas) tanpa merombak kode lama yang sudah lolos CI.

## Aturan 1 — Kontrak `requires` / `ensures` / `error` di Modul Inti
Setiap fungsi baru atau perubahan pada modul inti berisiko tinggi (`crates/elf64`, `crates/pmm`, `crates/vmm`, dan nantinya `HIPC` / *capability*) wajib:
- Menyatakan syarat masuk (*precondition* / `# Safety`) dan jaminan hasil (*postcondition*) secara eksplisit.
- Mengembalikan `Result<_, ErrorEnum>` atau memvalidasi invariant (mis. *alignment*, batas rentang, *already mapped*, *double free*) alih-alih berasumsi diam-diam.
- Menyertakan *unit test* positif dan negatif untuk setiap batas kontrak.

## Aturan 2 — *Runtime Self-Test* Wajib di QEMU + OVMF 4MB
Tidak ada subsistem inti baru yang dianggap selesai hanya karena lolos `cargo test` host atau `clippy`. Setiap subsistem baru wajib:
- Menyertakan *smoke-test* / *self-test* yang benar-benar dijalankan oleh CPU saat boot (mis. `PMM:`, `VMM: cr3=`).
- Menambahkan assertion marker serial ke `scripts/qemu-boot-test.sh` agar CI gagal jika jalur runtime rusak.

## Aturan 3 — Satu Gerbang Sebelum Centang `todo/`
Item pada `todo/` hanya boleh diubah menjadi `[x]` setelah seluruh gerbang berikut **hijau** pada commit yang sama:
1. `cargo fmt --all -- --check`
2. `cargo test --locked -p elf64 -p pmm -p vmm` (dan crate inti baru berikutnya)
3. `cargo clippy --locked ... -- -D warnings` (host, `x86_64-unknown-uefi`, dan `x86_64-unknown-none`)
4. Matrix penuh `rg01-qemu-matrix` (`-smp 1/2/4` × `1024M/2048M` pada `ubuntu-24.04` + OVMF 4MB)
