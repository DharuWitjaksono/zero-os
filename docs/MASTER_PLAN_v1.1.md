# ZERO OS Master Plan & Reference Matrix (v1.1 — Synced)

Repo: https://github.com/DharuWitjaksono/zero-os
Lisensi Core: PUBLIC / MIT (Open-Core)
Catatan Komersial: modul enterprise/BSP masa depan dipisah ke repo PRIVATE setelah kontrak IPC/driver Stage 7a stabil.
Bahasa & Arsitektur: 100% Rust, clean-room capability-based microkernel (tanpa kode GPL/LGPL/APSL/proprietary).
Toolchain: Rust 1.83.0 (targets: x86_64-unknown-uefi, x86_64-unknown-none).

## 1. Sumber Rekonsiliasi & Koreksi PDF

Sumber unik yang diaudit (2 dokumen unik + 1 duplikat):
1. Blueprint_Homogeneous_vs_Heterogeneous_Rust_OS_v1.1.pdf (11 hal, 15 Des 2026)
2. ZERO_OS_Master_Plan_v1.0.pdf (6 hal, 20 Des 2026)
3. 72e9214e.pdf (DUPLIKAT identik dari Blueprint v1.1 — bukan dokumen ke-3)

Koreksi wajib terhadap PDF lama (single source of truth = status live repo):
- Versi & Gate: "v0.4.2 / RG-01 NOT VALIDATED" (usang) -> Stage 1-6 VALIDATED / CLOSED di commit f4867c3 (CI 50888061105, 7/7 job hijau).
- Anti-False-Green CI: hapus "-display none || true" dari Master Plan v1.0 hal. 5. Semua test QEMU wajib pakai assertion marker ketat / isa-debug-exit.
- Visibilitas Repo: "repo privat" (Master Plan v1.0 hal. 3 & 6) -> PUBLIC / MIT (Open-Core).
- Palet Desktop (rekonsiliasi visual lock):
  * Historis `v0.6.0-baremetal` (`fb.rs` / `crates/zero-shell/src/oobe.rs` test theme / `scripts/qemu-boot-test.sh` marker `palette=warm_neutral ok`): masih merender token `AURORA v1.3` (`0x00F4_EFEA` / `0x00E8_E0D6` / `0x00B8_5A3A` / `0x002B_211A`).
  * **Design Authority aktif** ([`../DESIGN.md`](../DESIGN.md), commit `2f26874`): **AURORA v0.5 Visual Lock** (50% Apple × 50% HarmonyOS; Light `#F4F6FA` / `#E2E8F0` / `#0F766E` / `#1E293B` / `#0F172A`, Dark `#0B0E18` / `#181E34` / `#58C4FF`, Windows 11 `OUT OF PILLAR`) — **supersedes** `v1.3`. Migrasi pixel runtime `fb.rs` ke `v0.5` masih `PENDING`.
- Boot Contract: "BootInfo v2" -> BootInfo v3 (`BOOT_INFO_VERSION: u32 = 3`).
- Penomoran Stage 7: "Stage 7 = Native App Ecosystem" dipecah jadi:
  * Stage 7a: System Foundation (zero-abi, sm lifecycle, lift caps, AMD-Vi IOMMU)
  * Stage 7b: Native Apps & Desktop UX (zero-filer, zero-term, zero-monitor, zero-settings)
  * Stage 8: Windows Compatibility Layer (black-box reference: LiberNT)

## 2. Status Gate & Kejujuran Validasi (Per 25 Des 2026)

Status Stage 1–6: **VALIDATED / CLOSED (smoke & Ring 0/QEMU)** di `f4867c3` (tag `v0.6.0-baremetal`)
- CI Run `50888061105`: `completed / success` (`rust-checks` + 6/6 matrix `-smp 1/2/4` × `1024M/2048M`).
- Bare-metal `minimal` (`874a7c2` diag → `1907aea` fix): `09 MINIMAL OK` hijau di MSI B450M-A PRO MAX II + Ryzen 5 3600 + LG TV (fix spurious IRQ7/IRQ15 di `7449e60`, diagnostik `#GP` di `874a7c2`, dan fix `IA32_STAR[63:48] 0x0020 -> 0x0023` di `1907aea`, CI `50851599875`).
- Bare-metal `desktop` & IRQ1 (`1907aea` → `f4867c3`): USB SHA-256 `66116A1F5EA12339E99E025A485F8014B17934EB40A3E15527CF52707529C25B`, visual & PS/2 IRQ1 (`0x21`) OOBE bar movement terverifikasi lewat frame analysis `IMG_7870.MOV` (`17.76s`, `1280x720`).
- Stage 7a awal (`c04e267`, CI `50945079049`, `completed / success`): crate standalone `crates/zero-abi` (`#[repr(C)]`, `#![forbid(unsafe_code)]`, 5/5 host test; **belum di-wire** ke `zero-kernel` / `hipc` / `shm`).
- Sinkronisasi desain & CI hygiene (`2f26874` `DESIGN.md` AURORA v0.5, `591fc06` `ci.yml` + `AGENTS.md`, `84eb647` README): CI `51167803025` `completed / success` (7/7).
- Total unit test host saat ini: **84** `#[test]` across 18 workspace crate (`crates/boot-info` belum punya unit test).

Status UNVALIDATED / UNKNOWN / OPEN (tetap dicatat jujur):
- **AMD-Vi / Intel VT-d IOMMU:** `NOT IMPLEMENTED` (hard gate Stage 7a; `ahci` & `virtio-net` masih di Ring 0 dengan DMA identity-map `< 4 GiB`).
- **Stage 6 full desktop UX:** font rasterizer, window manager penuh, migrasi runtime `fb.rs` ke `v0.5`, `< 50 MB RAM` measurement, dan acceptance matrix runtime `TC-01..07` / `AX-01..03` / hotplug / DPI fisik masih `OPEN` / `NOT TESTED`.
- `06 AHCI` bare-metal: `SKIPPED` (dikunci READ-ONLY demi keamanan Windows di Adata SU650 256GB).
- `04d TMR` exact tick count bare-metal: `UNKNOWN` (tidak ada port serial fisik di PC MSI).
- Cross-vendor Intel (Lenovo 300e Gen 1): `NOT TESTED`.

## 3. Target Hardware & Safety Lock

Primary Bare-Metal Rig (MSI):
- CPU: AMD Ryzen 5 3600 (Zen 2, 6C / 12T) -> saat ini melebihi `percpu::MAX_CPUS = 8`.
- RAM: 16 GB DDR4 Adata XPG -> saat ini melebihi `DIRECT_MAP_BYTES = 4 GiB`.
- Mobo: MSI B450M-A PRO MAX II (target IOMMU = AMD-Vi / ACPI IVRS).
- GPU: Colorful RTX 2060 Super | Display: LG TV (HDMI).
- Storage: Adata SU650 256GB (SATA/AHCI, OS Windows — SAFETY LOCK: READ-ONLY ONLY), Klevv Cras C710 512GB (NVMe).

Secondary Cross-Vendor Test Candidate (Lenovo 300e Gen 1 - Windows):
- CPU: Intel Celeron N3450 (Apollo Lake, 4C / 4T) -> masuk `MAX_CPUS = 8`.
- RAM: 4 GB DDR4 -> masuk `DIRECT_MAP_BYTES = 4 GiB`.
- Storage: 128 GB eMMC (SDHCI/MMC, aman dari jalur AHCI/NVMe).
- Target: uji boot USB minimal lintas-vendor (Intel) setelah Secure Boot dimatikan.

## 4. Reference Matrix (Clean-Room Firewall)

Aturan keras:
- Boleh dipelajari lintas lisensi: perilaku eksternal, konsep arsitektur, kontrak ABI/IPC, karakteristik UX, dan test suite publik.
- DILARANG keras: copy, port, merge, atau AI code laundering dari repo GPL/LGPL/APSL/proprietary ke ZERO OS (MIT).

| Proyek / OS | Lisensi | Fokus Belajar (Perilaku & Karakteristik) | Stage Target | Batas Firewall |
| :--- | :--- | :--- | :--- | :--- |
| Redox OS | MIT | Ecosystem microkernel Rust, scheme/VFS IPC, pemisahan driver userspace | Stage 7a / 7b | Aman secara lisensi, tetap audit & tulis idiomatik ZERO OS |
| Theseus OS | MIT | Intralingual/state-spill modularity, manajemen resource berbasis ownership Rust | Stage 7a | Riset pola isolasi & lifetime crate |
| Asterinas | MPL-2.0 | Framekernel Rust (batas TCB unsafe kecil), mitigasi overhead syscall/ABI | Stage 7a | Konsep batas TCB & audit unsafe (jangan campur kode MPL) |
| Hubris | MPL-2.0 | Fault isolation ekstrem, static IPC, restart/supervisi service minimal | Stage 7a (sm) | Pola manifest, heartbeat, dan respawn service |
| Poplar | MPL-2.0 | Ergonomi Rust microkernel modern, desain compositor & channel IPC | Stage 7a / 7b | Konsep boundary crate & protokol IPC |
| seL4 | Whitepaper / Spec | Capability model formal, revocation tree, non-blocking fastpath | Stage 7a | Referensi desain teoritis (primary spec) |
| Zircon / Fuchsia | Spec / Paper | Model handle, VMO (zero-copy bulk data), channel control plane | Stage 7a | Pisah control plane (hipc) vs data plane (shm/VMO) |
| PureDarwin | APSL | Perilaku subsystem desktop/Unix, layer kompatibilitas user-space | Stage 7b | Black-box / konsep saja (no code reuse) |
| Wild OS (wildorigins/wildos) | GPL-3.0 | Hardening default (3 profil keamanan: Standard/Strict/Maximum, USB allowlist), privilege separation daemon hardware vs session UI (contoh: cooler), indikator kamera/mikrofon, restore point sebelum update + fallback boot menu (Space), versioning file per jam (Rewind), isolasi VM/folder/network opt-in, static inspection installer .exe | Stage 7b (UX/Policy) [DEFER] | BLACK-BOX / KONSEP SAJA. Bukan OS from scratch (Debian 13 + KDE + QEMU/libvirt VM Windows 11 Pro). Jangan dipakai buat referensi kernel atau Stage 8 compat layer. Dilarang copy kode GPL-3.0. |
| LiberNT (LiberNT/LiberNT) | GPL-3.0 (ReactOS GPL-2.0+) | LOCKED: referensi black-box Stage 8 — perilaku eksternal Win32/NT, daftar app kompatibel, test suite publik | Stage 8 (Compat) | BLACK-BOX KETAT. Uji perilaku eksternal saja, nol penyalinan kode/arsitektur internal GPL. |

## 5. Urutan Eksekusi Berikutnya (Strict Dependency Order)

Tahap 0 — Penutupan Doc Stage 6 (**SELESAI** di `141ddc4` / `8c65f82` / tag `v0.6.0-baremetal`):
1. [x] Commit `docs/MASTER_PLAN_v1.1.md` (`141ddc4`).
2. [x] Update `README.md` (`f4867c3`, `IRQ1` PASS, `PUBLIC / MIT Open-Core`, status jujur `06 AHCI` & `04d TMR`).
3. [x] Tag rilis `v0.6.0-baremetal` (screenshot bukti terkompresi di `docs/evidence/`, video bukti tidak masuk git).

Tahap 1 — Stage 7a (System Foundation — **IN PROGRESS**):
1. [x] `zero-abi` crate standalone (`c04e267`, CI `50945079049`, `#[repr(C)]`, `protocol_version: u16`, `#![forbid(unsafe_code)]`, 5/5 host test). *[PENDING]* Wiring `zero-abi` ke `zero-kernel` / `hipc` / `shm`.
2. [ ] `sm` lifecycle: manifest, heartbeat, capability revocation, respawn service.
3. [ ] Lift hardware caps: `MAX_CPUS = 16` (saat ini `8`, buka 12T Ryzen 5 3600) & `DIRECT_MAP_BYTES > 4 GiB` + `BitmapPmm` (saat ini `4 GiB`, buka 16 GB DDR4) + `acpi::MAX_LOCAL_APICS`.
4. [ ] AMD-Vi IOMMU (ACPI `IVRS`): **hard gate WAJIB** sebelum memindahkan driver DMA (`ahci`, `nvme`, `virtio-net`) mana pun ke Ring 3.

Tahap 2 — Stage 7b (Native Apps & Desktop Policy [DEFER sampai 7a beres]):
1. App native: `zero-filer`, `zero-term`, `zero-monitor`, `zero-settings`.
2. Adaptasi pola UX/policy terpilih dari Wild OS (privilege separation UI vs device daemon, profil keamanan, indikator akses device, rollback update).

Tahap 3 — Stage 8 (Windows Compatibility Layer [DEFER]):
1. Sub-gate inkremental: Console PE -> Win32 GUI dasar -> 3D/GPU + audio.
2. Gunakan test suite publik & perilaku eksternal LiberNT sebagai patokan black-box (clean-room firewall penuh).

Yang DIABAIKAN dulu sekarang:
- Jangan otak-atik UI/UX Stage 7b atau Windows Mode/Rewind ala Wild OS.
- Jangan sentuh Stage 8 / LiberNT sebelum Stage 7a selesai.
- Jangan aktifkan write path AHCI di PC MSI (Adata SU650 256GB).
