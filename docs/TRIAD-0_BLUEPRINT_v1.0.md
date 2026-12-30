# TRIAD-0 Blueprint v1.0

> **Three-Layer Assurance Stack di Atas Rust 1.101.0** — Memadukan Disiplin Rust, Ergonomi Blood, & Pembuktian Rattle untuk `DharuWitjaksono/zero-os`.

| Metadata | Nilai |
| --- | --- |
| **Baseline Repo** | `main @ cc0840a` (PR #50 merged; post-merge CI #373 PASS) |
| **Toolchain Pinned** | `Rust 1.101.0` (2024 Edition) |
| **Clone Lokal** | `E:\zero-os` |
| **Ritme Proyek** | Hobi & Santai (No Deadline) |
| **Tanggal Dokumen** | 30 Des 2026 |
| **SOP Acuan** | `docs/PR_MERGE_SOP_v1.3.md` |

## Arsitektur Tiga Lapis TRIAD-0

Seluruh komponen berjalan di atas **Rust `1.101.0`** tanpa fork compiler atau migrasi bahasa:

```text
[PILAR I: RUST CORE]            [PILAR II: BLOOD PATTERNS]         [PILAR III: RATTLE CONCEPTS]
Isolasi TCB & Guardrails   -->  Ergonomi & Property Test      -->  Bukti Formal Titik Kritis
- no_std + Framekernel min      - Explicit trait injection         - Kani 0.69.0 -> crates/cap
- unsafe budget 26/26           - RAII rollback guards             - Verus -> crates/vmm
- [static_mut_budget] (18->0)   - proptest 1.12.0 + shrinking      - Isolated workflow CI
- #![forbid(unsafe_code)]       - goblin 0.10.7 oracle (host)      - Tetap dipasangkan tes QEMU
```

## 1. Ringkasan Eksekutif & Status Repo Terkini

**TRIAD-0** adalah cetak biru jaminan mutu bertingkat untuk `DharuWitjaksono/zero-os` (clone lokal `E:\zero-os`) yang mengambil praktik terbaik dari **Rust**, **Blood**, dan **Rattle** *tanpa* memindahkan basis kode keluar dari Rust stable `1.101.0`. Nama `TRIAD-0` dipilih agar orisinal, selaras dengan identitas ZERO OS, dan bebas risiko merek dagang.

| Metrik Repo | Nilai | Keterangan |
| --- | ---: | --- |
| **Workspace member terjaga** | `26 / 26` | `scripts/check_unsafe_budget.sh` (PR #47–#48) |
| **Total baseline `unsafe`** | `232` | `64` di `crates/*`, `13` di `boot/uefi-loader`, `155` di `kernel/zero-kernel` |
| **Deklarasi `static mut`** | `18` | Seluruhnya di `kernel/zero-kernel/src/` (`10` inti, `8` tes) |
| **GitHub Operations** | Volatile | Current PRs, branch state, rulesets, and repository settings are recorded only in `docs/REPO_STATUS_SNAPSHOT.md`. |

> **Baseline reconciliation (30 Dec 2026):** This blueprint is aligned to `main @ cc0840a` (PR #50). PR #49 added this blueprint; PR #50 added the `[static_mut_budget]` gate and excluded raw identifiers such as `r#unsafe` from the unsafe-token count. Post-merge CI #373 passed 7/7 jobs. The 26/26 workspace-member unsafe-budget gate remains the Phase 0 evidence. Open follow-up items are tracked in `todo/DEFERRED_WORK.md`; do not infer completion of later TRIAD phases from a green general CI run.

**Tiga temuan kunci yang menentukan desain implementasi:**

- **Isolasi toolchain wajib:** Baik **Kani `0.69.0`** (`beta-2026-12-22`) maupun **Verus `0.2026.12.27.fb52791`** (`1.100.1`) belum berjalan langsung di atas stable `1.101.0`, sehingga verifikasi formal wajib dipisah ke workflow CI terdedikasi agar 7 *required checks* tidak terganggu.
- **`SyncUnsafeCell` belum stable:** Pada `rustc 1.101.0`, `core::cell::SyncUnsafeCell` masih `#[unstable(feature = "sync_unsafe_cell", issue = "95439")]`. Penghapusan 18 `static mut` wajib memakai wrapper lokal `UnsafeCell`, `MaybeUninit`, `Once`, IRQ-safe mutex, atau slot *per-CPU* `GS_BASE`.
- **Oracle host-only dengan asersi asimetris:** `proptest 1.12.0` dan `goblin 0.10.7` dipasang khusus di `[target.'cfg(not(target_os = "none"))'.dev-dependencies]` sehingga `crates/zero-pe` tetap `no_std`, nol dependensi produksi, dan `#![forbid(unsafe_code)]`.

## 2. Pilar III: Kani vs Verus untuk Bare-Metal `no_std`

Keduanya berperan melengkapi pengujian biasa pada ~5–15% kode paling kritis (*capability table*, *page table*, dan batas parser biner) — persis semangat kontrak formal ala Rattle, tetapi langsung di atas Rust.

| Dimensi Teknis | Kani `0.69.0` (`model-checking/kani`) | Verus `0.2026.12.27.fb52791` (`verus-lang/verus`) |
| --- | --- | --- |
| **Toolchain Pinned** | `beta-2026-12-22` (Rust 1.102 beta, `RUSTC_BOOTSTRAP=1` internal). Rencana stable eksak mulai `1.102.0` (4 Feb 2027). | `1.100.1-x86_64-unknown-linux-gnu` di `rust-toolchain.toml` (satu minor di bawah `1.101.0`). |
| **Target `crates/cap`** *(PRIORITAS #1)* | **Paling cocok untuk langkah pertama.** Harness mirip unit test (`kani::any()`); rilis 0.69.0 menambah *vacuity checks*, induksi rekursif, & *counterexample* konkret. | Sangat kuat untuk bukti *unbounded* via `spec fn` (`int`/`nat`), namun biaya anotasi & lemma jauh lebih tinggi. |
| **Target `crates/vmm`** *(TAHAP LANJUT)* | Terbatas: tanpa `asm!`, tanpa *unaligned deref*, tanpa konkurensi. Boundary `CR3`/`invlpg`/MMIO wajib di-stub. | **Lebih kuat untuk invarian page table.** Terbukti pada CortenMM / Asterinas (SOSP 2025) & Atmosphere (SOSP 2025); `transmute` tetap belum didukung. |
| **`asm!` & `global_asm!`** | Tidak didukung (`asm!` jadi `assert(false); assume(false);`; `global_asm!` menghentikan kompilasi bila terjangkau). | *Hardware intrinsics* tidak didukung; makro umum didukung. |
| **`static` / `alloc` / FP** | `static`, `Box`, `Rc`, `Arc` didukung. `f32`/`f64` memakai *over-approximation* (bisa memicu *spurious error*). | `static` & FP didukung parsial. `Vec`, `Box`, `Rc`, `Arc`, `HashMap` didukung. |
| **Raw Pointers & Atomik** | Parsial: *dangling deref* OK, *unaligned* & aliasing pelanggaran tidak. Konkurensi/data race di luar cakupan. | Raw pointer & `as` parsial; `transmute` ditolak. Atomik via `vstd`; *verified locks*/`spawn`/`join` didukung. |
| **Dukungan `#![no_std]`** | Tidak ada baris matriks khusus, namun rilis 0.67.0 memperbaiki error linking crate `#[no_std]`. | Tidak dirinci khusus pada halaman fitur resmi (update Mei 2026); perlu uji coba lokal. |
| **Studi Kasus Nyata** | `s2n-quic`, Firecracker, Cedar (paper ASE 2026, `arXiv:2607.01504v1`). | CortenMM/Asterinas (1.387 baris bukti / 23 fungsi, 21%), Atmosphere, VeriSMo (OSDI 2024). |

### Pola Isolasi CI (Tanpa Menyentuh `rust-toolchain.toml` 1.101.0)

Pisahkan job verifikasi formal ke workflow khusus (mis. `.github/workflows/triad-verify.yml`) agar tidak mengganggu 7 *required checks*. Untuk keamanan rantai pasok, pin action ke hash SHA commit spesifik; jalankan bukti ringan per PR dan pindahkan harness berat ke jadwal *nightly*.

```yaml
jobs:
  kani-cap:
    runs-on: ubuntu-24.04
    permissions:
      security-events: write   # opsional: keluaran SARIF (Kani 0.69.0)
    steps:
      - uses: actions/checkout@v4
      - name: Run Kani on cap crate
        uses: model-checking/kani-github-action@v1  # pin SHA commit saat masuk produksi
        with:
          kani-version: '0.69.0'
          working-directory: './crates/cap'
          command: 'cargo-kani'
```

> **Anti *Specification Problem* & Gap Bukti:** Bukti formal hanya menjamin kode cocok dengan *spesifikasi tertulis*, bukan bahwa spesifikasi sudah akurat terhadap perilaku hardware/ABI nyata. Selain itu, tolok ukur durasi eksekusi Kani/Verus di `ubuntu-24.04` untuk `crates/cap` & `crates/vmm` belum tersedia di sumber publik — wajib diukur lewat prototipe CI lokal.

## 3. Pilar I: Penghapusan 18 `static mut` (Rust 2024 Edition)

Di Rust 2024 Edition, lint `static_mut_refs` berstatus **`deny` secara default** karena membentuk `&` atau `&mut` ke `static mut` sangat rawan memicu *aliasing UB*. Saat ini seluruh **18 deklarasi `static mut`** terkonsentrasi di `kernel/zero-kernel/src/`:

- `arch_x86.rs` (4)
- `main.rs` (3)
- `sched_test.rs` (3)
- `ring3_test.rs` (2)
- `ahci_test.rs`, `fb.rs`, `pe_loader_test.rs`, `percpu.rs`, `shm_test.rs`, `smp.rs` (masing-masing 1)

| Pola Pengganti (Stable `1.101.0`) | Keamanan (Aliasing / IRQ / SMP) | Biaya Runtime / Kode | Target Ideal di `zero-kernel` |
| --- | --- | --- | --- |
| **Wrapper Lokal `SyncCell<T>`** (`#[repr(transparent)]` di atas `UnsafeCell`) | Rendah (manual penuh; rawan aliasing/race). Pengganti `core::cell::SyncUnsafeCell` yang masih *unstable*. | Nol overhead runtime; setara `static mut`. | `*_test.rs` single-thread atau tabel hardware yang selesai dimutasi sebelum IRQ/SMP aktif. |
| **`MaybeUninit<T>` + lock / `Once`** | Menengah; mencegah nilai default palsu saat boot, tetapi butuh `Once`/lock agar bebas aliasing. | Nol overhead setelah init selesai. | Buffer boot, tabel GDT/IDT/TSS di `arch_x86.rs`, state awal di `main.rs`. |
| **IRQ-Safe Mutex** (`cli` + spin + restore `RFLAGS`) | **Tinggi:** mencegah SMP race sekaligus deadlock/re-entrancy IRQ selama lock dipegang. | Operasi atomik `LOCK` + `pushfq/cli/popfq`. | `fb.rs` (bila logger/panic/IRQ menulis framebuffer) & antrean bersama di `smp.rs`. |
| **`Once`-style Init** (`AtomicU8` + `MaybeUninit`) | **Tinggi untuk write-once, read-many.** Aman `Acquire`/`Release`; hanya menghasilkan `&T`. | Sangat rendah (~30 baris lokal; 1 load `Acquire`). | Konfigurasi global `main.rs`, metadata statis GOP di `fb.rs`, deskriptor AP di `smp.rs`. |
| **Per-CPU via `GS_BASE`** (MSR `0xC000_0101` + `swapgs`) | Tinggi lintas core; tetap pakai atomik/`Cell`/CLI singkat agar kebal *nested IRQ* di core yang sama. | Minimal: 1 baca `gs:[offset]`, bebas *cache bounce*. | `percpu.rs` (ID core, current task, kernel stack, scratch TLS). |

### Urutan Refactor Teraman (Nol Tekanan Deadline)

1. **`*_test.rs` (8 deklarasi):** risiko IRQ/SMP nol — pindahkan ke variabel lokal stack, tipe `Atomic*`, atau wrapper `SyncCell` khusus tes.
2. **`fb.rs` (1):** metadata statis GOP ke `Once`, cursor/penulis ke IRQ-safe mutex agar *panic handler* tidak deadlock.
3. **`main.rs` (3):** pisahkan state *early-boot* write-once ke `Once` dan state pasca-IRQ ke IRQ-safe mutex.
4. **`smp.rs` (1):** ganti dengan atomik (`Acquire`/`Release`) untuk bring-up AP atau IRQ-safe mutex bila majemuk.
5. **`percpu.rs` (1):** slot *cache-line aligned* per core via `GS_BASE` + proteksi singkat terhadap *nested IRQ*.
6. **`arch_x86.rs` (4):** risiko tertinggi (GDT/IDT/TSS/IST) — kunci alamat `'static` `#[repr(C)]` stabil, selesaikan mutasi sebelum `sti`, atau lindungi update pasca-boot (`TSS.rsp0`) lewat slot per-CPU.

## 4. Pilar II: `proptest` + Differential Oracle `goblin` (`zero-pe`)

Pasang `proptest 1.12.0` (`MIT OR Apache-2.0`, MSRV `1.88`) dan `goblin 0.10.7` (`MIT`, MSRV `1.85`, 100M+ putaran fuzzing) sebagai **host-only dev-dependency** agar build kernel tetap nol dependensi dan `#![forbid(unsafe_code)]`. `goblin` lebih tepat dibanding `object 0.41.0` karena dirancang untuk input tidak tepercaya.

```toml
# crates/zero-pe/Cargo.toml
[target.'cfg(not(target_os = "none"))'.dev-dependencies]
goblin = { version = "0.10.7", default-features = false, features = ["pe64", "alloc"] }
proptest = "1.12.0"
```

### Strategi Structured Generator & Shrinking

- **Builder PE32+ minimal:** byte acak murni selalu gagal di `MZ`/`PE\0\0`/`0x20b`; mutasi parameter terstruktur.
- **Direktori data (`DIR_BASERELOC=5`, `DIR_IMPORT=1`, `DIR_TLS=9`):** uji `(0,0)`, setengah-nol, dan RVA dalam/luar batas section.
- **Overflow RVA/VA:** `ImageBase` di batas `PML4[1..256]` serta `VAddr+VSize` / `RawPtr+RawSize` dekat `u32::MAX`.
- **Section & F-01:** *unsorted*, duplikat, overlap, `VSize==0 && RawSize>0`, `RawPtr < SizeOfHeaders`, unaligned, plus mutator RWX & truncation.

### 3 Invarian Asimetris & Replay Deterministik

- **No-panic:** baik `zero-pe` maupun `goblin` dilarang panik pada input apa pun.
- **Acceptance subset:** setiap kali `zero-pe` mengembalikan `Ok(plan)`, `goblin::pe::PE::parse()` juga harus sukses dengan `image_base`, `entry`, dan batas section konsisten.
- **Explicit rejection:** input yang mengandung RWX, `DIR_TLS != 0`, atau header ilegal wajib ditolak `zero-pe` dengan **`assert_eq!` varian error spesifik** (bukan `.is_err()` polos).
- **CI replay:** gunakan `PROPTEST_RNG_SEED` dan commit folder `proptest-regressions/` ke git.

## 4.1 Verification record (30 December 2026)

The following repository/toolchain claims were checked against primary sources. These checks validate the cited metadata and compiler source; they do not establish that the corresponding tools have been integrated into ZERO OS CI.

| Claim | Verified result | Primary source |
|---|---|---|
| Verus release `0.2026.12.27.fb52791` toolchain | Its pinned Rust channel is `1.100.1`; this is separate from ZERO OS's `rust-toolchain.toml` (`1.101.0`). | [Verus release tag](https://github.com/verus-lang/verus/releases/tag/release/0.2026.12.27.fb52791) · [tagged rust-toolchain.toml](https://raw.githubusercontent.com/verus-lang/verus/release/0.2026.12.27.fb52791/rust-toolchain.toml) |
| proptest `1.12.0` MSRV | `rust-version = "1.88"` in the release manifest. | [proptest v1.12.0 manifest](https://github.com/proptest-rs/proptest/blob/v1.12.0/proptest/Cargo.toml) · [crates.io release](https://crates.io/crates/proptest/1.12.0) |
| `core::cell::SyncUnsafeCell` in Rust `1.101.0` | Still unstable, feature `sync_unsafe_cell`, tracking issue #95439. | [Rust 1.101.0 core cell source](https://github.com/rust-lang/rust/blob/1.101.0/library/core/src/cell.rs) |

The proposed `proptest`/`goblin` dependency graph and its final cargo-deny result remain unverified until the intended dependency versions are locked and the repository's actual license check is run. Do not describe the license check as passing based only on individual crate metadata.
## 5. Peta Jalan Santai `TRIAD-0` (1 PR = 1 Target)

TRIAD-0 is an independent assurance workstream and may proceed after its named prerequisites are met. It has no deadline and must not combine unrelated subsystems in one PR (per `docs/PR_MERGE_SOP_v1.3.md`).

| Fase | Status | Deliverable Utama | Kriteria Kelulusan (Fail-Closed / Proof) |
| --- | --- | --- | --- |
| **Fase 0** | `DONE` | `unsafe` budget gate `26/26` (PR #47, #48) + Ledger `D1–D4` (#45) | CI run `52584048089` & `52588338373` hijau; `26/26` workspace member terdaftar dan diuji *fail-closed*. |
| **Fase 1** | `PARTIALLY COMPLETE` | `[static_mut_budget]` + fix `r#unsafe`; remaining: review/clean up `[require_forbid]` annotations and comments | PR #50 implements the budget gate and raw-identifier exclusion; `zero-kernel = 18` remains the approved baseline. Do not mark Phase 1 complete until the remaining configuration review and its evidence are closed. |
| **Fase 2** | `NOT STARTED / NOT VERIFIED` | Pasang `#![forbid(unsafe_code)]` di 7 crate budget-`0` yang layak | Evaluasi `arch`, `boot-info`, `cap`, `pmm`, `shm`, `zero-compositor`, `zero-shell`; naikkan `require_forbid = true`. |
| **Fase 3** | `D3 / 8c-2` | `proptest 1.12.0` + `goblin 0.10.7` di `crates/zero-pe` | Ideal bareng penutupan `D1`/`D2`; verifikasi `cargo clippy --all-targets --target x86_64-unknown-none` abaikan dev-deps. |
| **Fase 4** | `D4` | `triad-verify.yml`: Kani `0.69.0` (`cap`) → Verus (`vmm`) | Terpisah dari `rust-toolchain.toml` `1.101.0`; mulai 1 invariant `cap` (*rights intersection-only*) + ukur durasi runner. |
| **Fase 5** | `OPSIONAL` | Refactor bertahap 18 `static mut` + *supply-chain polish* | Ikuti urutan `*_test.rs` → `fb` → `main` → `smp` → `percpu` → `arch_x86`; tambah *offline signing*, attestation, & disabled-features doc. |

### Item Belum Terkonfirmasi (Wajib Uji Lokal Saat Eksekusi)

- Durasi aktual job Kani `0.69.0` & Verus `0.2026.12.27` di runner `ubuntu-24.04` untuk `crates/cap` dan `crates/vmm`.
- Perilaku *edge-case* `#![no_std]` murni tanpa `std`/`alloc` pada Kani `0.69.0` dan Verus `0.2026.12.27`.
- Apakah `cargo clippy --all-targets --target x86_64-unknown-none` di CI bersih dari dev-dependencies `proptest`/`goblin`.
- Tipe eksak & konteks IRQ/SMP masing-masing 18 `static mut` di `zero-kernel` serta penerimaan `goblin 0.10.7` pada kasus F-01.

## 6. Sumber Primer & Referensi Terverifikasi

1. Kani Release Notes & Pin Policy — <https://github.com/model-checking/kani/blob/main/RELEASE.md>
2. Kani Rust Feature Support — <https://model-checking.github.io/kani/rust-feature-support.html>
3. Kani: A Model Checker for Rust (ASE 2026) — <https://arxiv.org/html/2607.01504v1>
4. Kani GitHub Action — <https://github.com/model-checking/kani-github-action>
5. Verus Repository & Install Guide — <https://github.com/verus-lang/verus> | <https://github.com/verus-lang/verus/blob/main/INSTALL.md>
6. Verus Feature Support — <https://verus-lang.github.io/verus/guide/features.html>
7. KVerus / CortenMM Case Study (SOSP 2025) — <https://arxiv.org/html/2605.03822v2>
8. Rust 2024 `static_mut_refs` Lint — <https://doc.rust-lang.org/beta/nightly-rustc/rustc_lint/static_mut_refs/static.STATIC_MUT_REFS.html>
9. `core::cell` Source (`SyncUnsafeCell` #95439) — <https://doc.rust-lang.org/src/core/cell.rs.html>
10. `proptest` 1.12.0 & `goblin` 0.10.7 — <https://github.com/proptest-rs/proptest> | <https://github.com/m4b/goblin>
11. Laporan Deep Research Lengkap — <https://share.gemini.google/Mhzv00i4RMH3>
