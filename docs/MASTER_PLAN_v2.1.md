> **HISTORICAL / SUPERSEDED FOR CURRENT STATUS:** Dokumen ini dipertahankan sebagai rekaman desain v2.1. Untuk status konsolidasi Stage 1-12 terkini, gunakan [MASTER BLUEPRINT v2.4](MASTER_BLUEPRINT_v2.4.md). Jangan menggunakan status historis di file ini sebagai status repository saat ini.

# ZERO OS — Master Blueprint v2.1 (Tahap 1–12)

**Source:** `ZERO_OS_Master_Blueprint_v2.1_Clean.pdf` (25 Desember 2026) — edisi konsolidasi tunggal menggantikan Master Plan v1.0 (Tahap 1–8) & Blueprint Bit-Level Tahap 9–12.
**Status Spesifikasi:** `DRAFT SPECIFICATION — NOT YET VALIDATED` (pada bagian yang belum diaudit/dibuktikan di runtime).
**Arsitektur Terkunci:** 100% Rust clean-room microkernel (**Model B HBAS**, `no_std`, `HIPC 0x100`, Service Manager `sm`, baseline `v0.5.2`).
**Target Utama:** `x86-64` dulu, lalu `ARM64` setelah fondasi stabil.

---

## 0. Rekonsiliasi Jujur: Snapshot PDF v2.1 vs Repo Live (`E:\zero-os`)

`ZERO_OS_Master_Blueprint_v2.1_Clean.pdf` (hal. 1–2) masih memuat catatan snapshot lama (`20 Des: v0.4.2`, `Stage 7 parkir`, `utang MSI terbuka`). **Bukti repo live `E:\zero-os` TIDAK di-downgrade** — tabel di bawah mencatat selisihnya secara eksplisit:

| Item | Klaim Snapshot PDF v2.1 | Kondisi Live `E:\zero-os` (`origin/main`) | Status |
| --- | --- | --- | --- |
| Stage 6 (`MSI` bare-metal) | `utang MSI terbuka` / `LAPIC_TIMER, 08d IRQ, 06 AHCI` | **CLOSED on bare-metal MSI** (`f4867c3`, tag `v0.6.0-baremetal`, CI run `50888061105`, 7/7); `08d IRQ` (`from_cpl3 >= 1`) & `IRQ1` OOBE verified. Caveat jujur tetap aktif: `04d TMR` exact bare-metal tick count `UNKNOWN` (no serial port), `06 AHCI` bare-metal `SKIPPED` (locked read-only untuk melindungi Windows di `Adata SU650 256GB`). | **LIVE AHEAD OF PDF** |
| Stage 7 (`zero-abi` / `sm` / `cap` / `shm`) | `Stage 7 parkir` | **7a–7c VALIDATED** — 7a `zero-abi` ↔ `hipc` (`1980c0d`, PR #4); 7b `sm` lifecycle host (`f0bd1d9`, PR #5) + runtime `sm_test.rs` (`5197256`, PR #7, run `51887925506`, 7/7); 7c `Rights(u32)`, `SHM` constants/header, `object_id == 0`, `SyscallNumber` (`bcd8d87`, PR #8, run `51895932401`, 7/7). Native apps **NOT STARTED**. | **LIVE AHEAD OF PDF** |
| Anti-cheat guard | Disebut di T10 (`anti-cheat-check.sh ci`) | **ACTIVE & PUSHED** (`8e21042`, `scripts/anti-cheat-check.sh` + `.git/hooks/pre-commit` + step `Anti-cheat guard` di `.github/workflows/ci.yml`). | **LIVE ACTIVE** |
| Visual spec | `AURORA OS Visual Blueprint v0.6` | Disinkronkan ke [`DESIGN.md`](../DESIGN.md) (`SPEC UPDATED — NOT YET VALIDATED`). | **SYNCED** |
| Kontrak `HipcHeader` (16 B) | `magic_ver: u16, opcode: u16, len: u16, flags: u16, cap_slot: u32, sender_id: u32` (hal. 6) | `magic: u32 (0x4350_4948), cmd_id: u32, protocol_version: u16 (1), data_len: u16, handle_count: u8, flags: u8, reserved: u16` (`crates/zero-abi/src/lib.rs`) | **RESOLVED** — layout `zero-abi` diadopsi pada `1980c0d`; layout PDF adalah snapshot historis. |

> **Keputusan kontrak:** layout `HipcHeader`, `ShmHeader`, `SHM_PAGE_SIZE`/`SECTOR_SIZE_512`, `Rights(u32)` (`#[repr(transparent)]`), dan `SyscallNumber` di `crates/zero-abi` adalah satu sumber kebenaran (`1980c0d`, `5197256`, `bcd8d87`). Native apps belum dimulai; `pcid`, migrasi DMA (menunggu IOMMU Stage 9), `max_restarts → Failed` runtime test, bare-metal USB smoke test Rust `1.101.0`, dan `ahci root_cluster < 2` tetap `[DEFER]`.

---

## 1. Pilar Arsitektur & Model B HBAS

Prinsip integrasi: *"Heterogeneous in references; homogeneous in engineering discipline."*

- **Hard Separation Rule:** Referensi **Kernel / Systems** (`ZERO OS`) dan **UI/UX** (`AURORA OS` / `WinRust` / `Horizon Launcher`) dipisahkan tegas.
- **Clean-Room Firewall:** Ambil arsitektur, invarian, dan disiplin rekayasa saja. Nol copy-paste kode GPL/LGPL/proprietary ke core MIT. `LiberNT` hanya referensi perilaku black-box.

| Kelas | Layer | Cakupan & Batas Wajib |
| --- | --- | --- |
| `R0` | Ring 0 TCB Statis | trap/syscall/IRQ, paging/`CR3`, `pmm`, scheduler dasar, `sync`, `lapic`, `cap`, `hipc` fast-path (~5% TCB, statis tanpa hot-swapping). |
| `R1` | Driver Adapter | Hardware/MMIO/DMA terisolasi di belakang trait seragam + **IOMMU wajib sebelum DMA Ring 3**. |
| `R2` | System Service | `sm`, VFS, network control (`smoltcp`), kebijakan capability & kuota resource (RAM/CPU). |
| `R3` | Domain Logic Murni | `#![forbid(unsafe_code)]`, host-testable (`cargo test`), lolos Miri. |
| `R4` | UI/UX & Compat Layer | `AURORA OS` / `WinRust` / `Horizon Launcher` (terpisah dari kernel) + compatibility layer Windows bertahap. |

**4-Level Gate Status (dilarang dilompati):** `IMPLEMENTED` → `BUILT` → `TESTED` → `VALIDATED` (bukti runtime asli: serial log, `isa-debug-exit`, SHA-256, atau screenshot).

---

## 2. Peta Terpadu Tahap 1–12 (`T1–T12`)

Penyelarasan tunggal: **T6** = prototipe shell VM (`virtio-gpu` / GOP); **T9.6** = modesetting 2D bare-metal; **T11** = compositor & UI harian matang (`AURORA OS v0.6`); **T8** (Windows Compatibility) dieksekusi bertahap di belakang T9–T11 lewat `12.S8a → 12.S8b → 12.S8c`.

| Tahap | Fokus Subsistem | Referensi Clean-Room | Output / Exit Criteria | Status Live (25 Des 2026) |
| --- | --- | --- | --- | --- |
| `T1` | Bootloader UEFI & `no_std` (`RG-01`) | `uefi-rs` (`=0.32.0`), Redox OS | `BootInfo` + `isa-debug-exit` + serial log QEMU+OVMF nyata | **VALIDATED (CI)** |
| `T2` | Memory & Scheduling | Zircon, Redox OS | Paging, preemptive scheduler, uji RAM `<= 1 GiB` | **VALIDATED (Ring 0 / QEMU)** |
| `T3` | IPC & Capability | Atmosphère/Mesosphere, Zircon | `HIPC` zona TLS `0x100`, `sm`, nol auto-FFI di hot path | **VALIDATED (Ring 0 self-test)** |
| `T4` | Storage & Filesystem | `rust-osdev/acpi`, `rust-fatfs`, RedoxFS | Parser ACPI/AML bersih & layanan storage user-space | **VALIDATED (RO on QEMU)** — bare-metal AHCI `SKIPPED` |
| `T5` | Network & Drivers | `smoltcp`, `virtio-drivers` | Network stack Rust & driver terisolasi | **VALIDATED (QEMU)** — bare-metal NIC/IOMMU pending |
| `T6` | Prototipe Display, Shell & OOBE (VM) | `virtio-gpu`, `fontdue`, Smithay | `zero-compositor`, `zero-shell` `< 50 MB` RAM, OOBE 4 langkah | **CLOSED bare-metal MSI (boot/OOBE scope)** (`d20e874`, `v0.6.1-baremetal`); touch, a11y, hotplug, DPI `[DEFER]` |
| `T7` | Native App Ecosystem & ABI | `zero_os_prototype.html` | `zero-abi` (7a) → `sm` lifecycle (7b) → `Rights`/`SHM`/`SyscallNumber` (7c) → `zero-filer`, `zero-term`, `zero-monitor`, `zero-settings` | **7a–7c VALIDATED** (`1980c0d`, `5197256` run `51887925506`, `bcd8d87` run `51895932401`); native apps **NOT STARTED** |
| `T8` | Windows Compatibility (Terkunci) | LiberNT (black-box), Wine, WDK Docs | Dieksekusi bertahap lewat `12.S8a → S8b → S8c` | `LOCKED` |
| `T9` | Bare-Metal Driver Stack & IOMMU | Redox OS, QNX, Genode, Tock, Open Nexus OS | VT-d/AMD-Vi aktif sebelum DMA Ring 3, log `-smp 2+`, restart driver | `PLANNED` |
| `T10` | Security, Sandbox & Clean-Room | seL4, Asterinas, Theseus, OpenHarmony, Open Nexus OS | `cargo-deny`, Miri, fuzz IPC, `TokenID`/`APL`/`ACL`, `anti-cheat-check.sh ci` | **Partial (`anti-cheat-check.sh` active `8e21042`)** |
| `T11` | Daily-Driver UI/UX (`AURORA OS v0.6`) | Redox Orbital, AURORA v0.6, `flux-launcher`, `smooth` (MIT crates) | Kompositor + Horizon Launcher, screenshot Light/Dark/Opaque + SHA-256 | `PLANNED` (`DESIGN.md` synced to `v0.6`) |
| `T12` | Safe Installer, A/B Update, `S8a–c` & 1.0 | GleamOS (anti-pattern), Open Nexus OS, `flux-launcher` | Live USB aman (Anti-GleamOS), A/B rollback, `12.S8a–c`, `zstd -19` + SHA-256 | `PLANNED` |

> **Catatan audit eksternal:** Hindari auto-translasi FFI di hot path microkernel/HIPC (mengacu audit `erkamyaman/rust-anything`: overhead panggilan kecil `0.56x–0.72x` dan risiko UB).

---

## 3. Invarian Bit-Level Tahap 9–12 (Target Kontrak)

### 3.1 Tahap 9 — IOMMU (`VT-d` / `AMD-Vi`), NVMe, `HIPC` & `SPSC SHM`
- **Blocker Gate 9.0 (IOMMU):** Dilarang memindahkan driver DMA (`NVMe`, `AHCI`, `xHCI`, `NIC`) ke Ring 3 sebelum Intel VT-d / AMD-Vi aktif dan terbukti menolak akses DMA liar.
  - ACPI `DMAR` checksum modulo 256 wajib `== 0` (gagal → fail-closed).
  - Root Entry (16 B, `align(4096)`): `qword[0]` bit `0 = P`, bits `11:1 = 0`, bits `63:12 = CTP` (mask `0x000F_FFFF_FFFF_F000`); `qword[1] = 0`.
  - Context Entry (16 B, `align(4096)`): `qword[0]` bit `0 = P`, bit `1 = FPD` (`0`), bits `3:2 = T` (`00b`), bits `63:12 = SLPTPTR`; `qword[1]` bits `2:0 = AW` (`010b` = 48-bit / 4-level), bits `23:8 = DID`.
  - Second-Level PTE (64-bit): bit `0 = R`, bit `1 = W`, bit `7 = SP`, bits `51:12 = ADDR`.
  - Anti-UAF DMA: unmap → IOTLB invalidation → `fence(Ordering::SeqCst)` sebelum frame dikembalikan ke PMM.
- **NVMe Queue Entries:**
  - `SQE` (64 B, `align(64)`): `+0x00 opcode`, `+0x01 flags`, `+0x02 cid`, `+0x04 nsid`, `+0x18 prp1` (`& 0xFFF == 0`), `+0x20 prp2`, `+0x28 cdw10..11` (LBA), `+0x30 cdw12[15:0]` (NLB 0-based).
  - `CQE` (16 B, `align(16)`): `+0x0C cid`, `+0x0E status` (bit `0` Phase Tag `P`; `(status >> 1) == 0` sukses).
  - Doorbell MMIO: `0x1000 + (2 * qid) * (4 << cap_dstrd)`; urutan: tulis SQE → `fence(Ordering::Release)` → `write_volatile(doorbell, new_tail)`. Dilarang `&T`/`&mut T` ke MMIO/DMA.
- **SPSC SHM Ring (`align(4096)`):** `head` dan `tail` (`AtomicU32`) dipisah cache line (`align(64)`), `CAP` pangkat 2 (`idx & (CAP - 1)`), Release/Acquire ordering.
- **Restartability & Quotas:** `sm` mencabut capability lama dan respawn driver crash tanpa reboot + anti crash-loop (tahan respawn jika hidup `< 60` detik). Kuota RAM/CPU per service mencegah OOM global. Domain logic driver wajib `#![forbid(unsafe_code)]`.
- **HIPC Control Header (16 B):** **RESOLVED** — `zero-abi` ↔ `hipc` validated at `1980c0d`; see Bagian 0.

### 3.2 Tahap 10 — Security, Capability & Clean-Room Gate
- **`CapHandle` (64-bit):** bits `15:0 = slot_index`, `31:16 = generation` (proteksi ABA), `47:32 = rights_mask` (intersection-only: tolak jika `(requested & !parent) != 0`), `63:48 = obj_tag`.
- **Address & W^X:** canonical `(((addr as i64) << 16) >> 16) as u64 == addr`; larang `RW=1` (bit `1`) bersamaan dengan `NX=0` (bit `63`).
- **`TokenID` / `APL` / `ACL`:** `system_grant` / `user_grant` / `manual_settings`; level `normal` / `system_basic` / `system_core`; fail-closed pada endpoint tanpa izin.
- **Pipeline Bukti Otomatis:** host test → Miri → QEMU/bare-metal, `cargo-deny` + SPDX firewall, `scripts/anti-cheat-check.sh ci`.

### 3.3 Tahap 11 — Compositor & Daily-Driver UI/UX (`AURORA OS v0.6`)
- Detail lengkap di [`DESIGN.md`](../DESIGN.md) (50% Apple × 50% HarmonyOS, Win 11 `OUT OF PILLAR`).
- `DamageRect` (16 B: `x, y, w, h: u32`) wajib lolos `checked_add`/`checked_mul(4)` terhadap `fb_w`, `fb_h`, `stride_bytes`.
- Split `crates/core` (`#![forbid(unsafe_code)]`) vs `crates/compose`; watchdog `< 1 MB` (`--try`/`--restore`); 4 resolusi target (`1280×720`, `1920×1080`, `2560×1600`, `1024×600`) + solid `E0–E4` fallback.

### 3.4 Tahap 12 — Safe Installer, A/B Update & `S8a–c`
- **Anti-GleamOS Installer Rule (`SAFETY`):** dilarang installer no-USB yang menyentuh SSD Windows utama (`Adata SU650 256GB` atau disk sistem aktif). Wajib Live USB ISO, enumerasi disk serial + ukuran, konfirmasi ganda manusia, dan mode dry-run.
- **A/B Atomic Boot Manifest (`64 B + Ed25519 64 B`):** `+0x00 magic` (`b"ZEROBOOT"`), `+0x08 version: u16`, `+0x0A active_slot: u8` (`0=A, 1=B`), `+0x0B boot_attempts_left: u8` (reset ke `3` hanya setelah boot sehat; `0` → auto-rollback), `+0x0C reserved0: u32` (`0`), `+0x10 payload_len: u64`, `+0x18 payload_sha256: [u8; 32]`, `+0x38 reserved1: [u8; 8]` (`0`). Gagal verifikasi signature = tolak boot slot.
- **Stage 8 Expansion:** `12.S8a` Console PE → `12.S8b` Win32 GUI dasar → `12.S8c` GPU 3D + Audio (*kernel-level anti-cheat & DRM tidak didukung di 1.0*).
- **Rilis 1.0:** reproducible build, signed binary/ISO, `zstd -19`, `SHA256SUMS.txt`, crash reporter lokal (nol telemetry).

---

## 4. Daftar Item `[DEFER]` & `[DROP]`

| Item / Referensi | Status | Alasan |
| --- | --- | --- |
| Formal verification penuh (`Isabelle/HOL` ala seL4) | `DEFER` | Membuat proyek macet bertahun-tahun sebelum 1.0. |
| `DSoftBus` / distributed mesh (OpenHarmony) | `DEFER` | Distraksi sebelum Stage 7/8/9 stabil. |
| `fluxlauncher.com` controller nav & privacy masking | `DEFER` | Polish UI pasca-1.0, bukan blocker. |
| `fursonek/smooth` v0.4 daily-driver trial (build `26300`) | `DEFER` | Terlalu dini & belum code-signed; pakai `--try` saja. |
| `ArkTS` / `ArkUI` (`.abc` Panda bytecode) | `DROP` | Melanggar arah 100% Rust native. |
| `fursonek/smooth` binary (`GNU GPL v3`) | `DROP` | Kontaminasi GPLv3; hanya crate MIT/Apache (`motion`/`shapes`/`compose`) yang boleh dirujuk. |
| HongMeng kernel (HarmonyOS NEXT) sebagai referensi kode | `DROP` | Proprietary / closed source. |
| Installer no-USB ala GleamOn (GleamOS) | `DROP` | Mengancam SSD Windows utama (`Adata SU650 256GB`). |
| `Everything IPC` / `VCRUNTIME140.dll` di ZERO OS | `DROP` | Melanggar `no_std` & clean-room. |
| Theseus SAS/SPL (tanpa MMU Ring 3) | `DROP` | Tidak aman untuk isolasi proses & Stage 8. |
| HelenOS, Aero, Haiku, Android Flux Launcher (`oleta`) | `DROP` | Redundan / di luar jalur. |

---

## 5. Sumber Terverifikasi
- Baseline internal: `ZERO_OS_Master_Blueprint_v2.1_Clean.pdf`, `AURORA_OS_Visual_Blueprint_v0.6.pdf` (25 Des 2026), dan `docs/MASTER_PLAN_v1.1.md`.
- Smooth (`GPLv3` app + `MIT/Apache-2.0` crates): `https://github.com/fursonek/smooth`
- Impossible OS: `https://github.com/rizonesoft/impossible-os` (`demo-26.11.29`)
- PureDarwin (`2026.12` & `2026.12.1`): `https://puredarwin.org/`
- Ubuntu 24.04 OVMF 4MB Gotcha: `https://github.com/hashicorp/packer-plugin-qemu/issues/217`
- OpenHarmony & Security Model (`Apache-2.0`): `https://en.wikipedia.org/wiki/OpenHarmony` & `https://blog.ostorlab.co/harmonyos-security-testing.html`
