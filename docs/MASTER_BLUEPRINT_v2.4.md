---
title: "ZERO OS - Master Blueprint (Tahap 1-12)"
subtitle: "Dokumen induk tunggal - Edisi sinkron v2.4"
author: "ZERO OS Project"
date: "27 Desember 2026"
lang: "id-ID"
---

# ZERO OS - MASTER BLUEPRINT v2.4

**DOKUMEN INDUK TUNGGAL | 27 DESEMBER 2026**
Peta arsitektur, status implementasi, kontrak teknis, gate validasi, dan rencana eksekusi ZERO OS.

> **Repository status:** `DharuWitjaksono/zero-os`. Baseline `main`, merge PR, dan status CI terbaru mengikuti [`docs/REPO_STATUS_SNAPSHOT.md`](REPO_STATUS_SNAPSHOT.md); blueprint ini tidak membekukan hash `main` maupun status PR/CI yang bersifat volatil.
> **Stage 8:** 8a `VALIDATED`; 8b-1 `HOST-TESTED`; 8b-2 `HOST-TESTED`; 8b-3 `NOT STARTED`; 8c `LOCKED`. Belum ada bukti PE loader QEMU/Ring 3.

## Otoritas status dan aturan membaca bukti

Blueprint ini adalah satu-satunya ringkasan status tahap 1-12 yang dipelihara. Kode dan bukti runtime pada `main` tetap menjadi bukti primer; dokumen spesifikasi per subsistem menjelaskan kontrak teknis. PR terbuka hanya boleh dibaca sebagai usulan, bukan status implementasi.

**Hierarki bukti:** (1) source dan commit merged di `main`; (2) PR merged dan workflow/runtime evidence; (3) PR terbuka sebagai `SPEC DRAFT`; (4) blueprint ini sebagai ringkasan konsolidasi. Status `VALIDATED` selalu dibatasi pada skenario yang benar-benar diuji.

| Label | Makna |
|---|---|
| `VERIFIED IN REPO` | Ditemukan langsung pada source / commit / struktur repository yang diperiksa pada snapshot ini. |
| `VALIDATED` | Bukti test/runtime yang disebutkan tersedia; cakupannya tidak meluas di luar skenario tersebut. |
| `SPEC DRAFT` | Usulan spesifikasi; belum menjadi implementasi atau hasil runtime. |
| `REPORTED` | Klaim historis yang belum dapat dikonfirmasi ulang secara independen melalui akses yang tersedia. |
| `DEFER` | Ditunda dan tetap terkunci sampai gate/milestone yang disebutkan terpenuhi. |
| `DROP` | Tidak diadopsi dalam desain ini. |

**Prinsip integritas:** jangan menaikkan status dari `IMPLEMENTED` ke `VALIDATED` tanpa bukti runtime nyata. CI yang lulus untuk perubahan dokumentasi hanya memvalidasi pipeline PR, bukan fitur yang dideskripsikan.

## Perubahan utama dari v2.3

- Menautkan baseline repository dan status PR yang bersifat sementara ke file snapshot repository terpisah.
- Stage 8a tetap `VALIDATED`; Stage 8b spec kini memuat keputusan SMEP/SMAP, fault-injection rollback, dan provenance fixture sintetis.
- Koreksi user PML4 range menjadi `PML4[1..256)` (batas atas eksklusif).
- Koreksi T1: `BOOT_INFO_VERSION = 3`, bukan v2.
- Klarifikasi beda `Rights(u32)`, `cap::Handle(u32)`, dan target `CapHandle` 64-bit.
- Perjelas posisi bit dan nilai pada Second-Level PTE; tambahkan jalur ACPI `IVRS` untuk AMD-Vi sebagai pekerjaan Stage 9.
- Jadikan Markdown ini sebagai sumber status konsolidasi; PDF adalah hasil render, bukan dokumen yang diedit terpisah.

> **POSISI ARSITEKTUR - 27 DESEMBER 2026 / T1-T7 berstatus VALIDATED dalam cakupan CI/QEMU masing-masing; Stage 8a (parser PE32+ + kernel runtime self-test) VALIDATED. Stage 8b-1 (strict layout validator) dan Stage 8b-2 (pure `no_std` 4 KiB mapping plan) telah merged dan berstatus HOST-TESTED; belum ada PE-loader QEMU/Ring 3 proof. Stage 8b-3 belum dimulai. Stage 8c (8c-1 compiler-produced PE/import/reloc/minimal NTDLL → 8c-2 GPU/audio) dan T9-T12 belum diimplementasikan/divalidasi. Lihat `docs/REPO_STATUS_SNAPSHOT.md` untuk baseline `main`, PR, dan CI terbaru.**

# 1. Pilar Arsitektur & Model B HBAS

Prinsip integrasi: "Heterogeneous in references; homogeneous in engineering discipline." Tujuannya mencegah Frankenstein OS melalui kontrak eksplisit untuk BootInfo, Memory/Process ABI, zero-abi/HIPC, Driver/Capability policy, dan compatibility behavioral tests.

| Pilar | Keputusan kanon |
|---|---|
| Visi pengguna | OS dengan rasa Windows 11 yang bersih: bebas bloat/iklan; aplikasi dan game Windows ditargetkan melalui compatibility layer clean-room secara bertahap. Windows 11 adalah referensi ergonomi sekunder, bukan pilar identitas arsitektur. |
| Kernel & bahasa | 100% Rust microkernel (HBAS), no_std; toolchain CI dipatok Rust 1.101.0; target x86_64 lebih dahulu, ARM64 setelah fondasi stabil. |
| Kontrak inti | HIPC zone 0x100, service manager (sm), zero-abi, capability policy; tidak ada auto-translasi FFI di hot path kernel/HIPC. |
| Hard Separation Rule | Kernel/systems ZERO OS dipisahkan dari UI/UX AURORA OS, WinRust, dan Horizon Launcher. Referensi visual tidak boleh bercampur dengan kontrak kernel. |
| Clean-room firewall | Ambil arsitektur, invarian, dan disiplin engineering; tidak menyalin atau melaundering kode proprietary/GPL/LGPL ke core MIT. LiberNT hanya referensi perilaku black-box. |

## Model layer R0-R4

| Kelas | Layer | Cakupan dan batas wajib |
|---|---|---|
| R0 | Ring 0 TCB statis | Trap/syscall/IRQ, paging/CR3, PMM, scheduler dasar, sync, LAPIC, capability, HIPC fast-path. Target TCB kecil dan statis; tanpa hot-swapping. |
| R1 | Driver adapter | Hardware/MMIO/DMA di belakang trait seragam. IOMMU wajib aktif dan tervalidasi sebelum DMA dipindah ke Ring 3. |
| R2 | System service | sm, VFS, network control (smoltcp), kebijakan capability dan kuota RAM/CPU. |
| R3 | Domain logic murni | #![forbid(unsafe_code)], host-testable melalui cargo test. Contoh: crates/zero-pe untuk parser Stage 8a. |
| R4 | UI/UX & compatibility | AURORA OS/Horizon Launcher terpisah dari kernel; compatibility Windows bertahap: Console PE, Win32 GUI, lalu GPU/audio. |

> **4-LEVEL GATE - TIDAK BOLEH DILOMPATI / IMPLEMENTED (kode ditulis) -> BUILT (compile/CI hijau) -> TESTED (cargo test/Miri lulus) -> VALIDATED (bukti runtime asli: serial log, isa-debug-exit, SHA-256, atau screenshot). Status hanya berlaku pada cakupan yang benar-benar diuji.**

## 2. Pembanding eksternal & peta lima fase

| Aspek | Impossible OS (referensi) | PureDarwin (referensi) | Keputusan ZERO OS |
|---|---|---|---|
| Inti/bahasa | C freestanding + NASM; clang 19; GPL-3.0-only. | Darwin 25.5 / XNU; APSL; SDK header open-source. | Tetap 100% Rust clean-room no_std microkernel. |
| Image | GPT system-disk.img + VirtualBox VDI. | Profil terpisah: minimal, wayland, full, sb. | Mulai dari satu image minimal sebelum profil desktop. |
| CI/uji | Suite besar, matrix 1/2/4 CPU, todo modular. | Build mandiri di Linux; Known Issues transparan. | QEMU -smp 1/2/4, RAM 1-2 GiB, todo modular. |
| Rilis | Demo bila semua tes hijau. | zstd + verifikasi tanda tangan. | zstd -19 + SHA256SUMS.txt + Known Issues. |

FASE 0 Repo/todo selesai -> FASE 1 RG-01 OVMF tervalidasi -> FASE 2 SMP 1/2/4 CI tervalidasi -> FASE 3 T7 selesai dan T8a tervalidasi; T8b aktif sebagai spesifikasi -> FASE 4 T9-T12, S8b-c, dan rilis 1.0.

# 3. Peta Terpadu Tahap 1-12

Snapshot status repository pada 27 Desember 2026. VALIDATED selalu dibatasi pada cakupan yang dinyatakan; tidak berarti seluruh target akhir tahap telah selesai.

| Tahap | Fokus | Bukti / kontrak / catatan aktual | Status |
|---|---|---|---|
| T1 | UEFI boot & RG-01 | `BootInfo` v3 (`BOOT_INFO_VERSION = 3` verified in `crates/boot-info/src/lib.rs`); serial log QEMU + OVMF. CI run 50600584609. | VALIDATED |
| T2 | Memory & scheduling | Paging, CR3, preemptive scheduler; CI run 50608128534. | VALIDATED |
| T3 | IPC & capability | HIPC 0x100, sm, capability guards; CI run 50611060540. | VALIDATED |
| T4 | Storage & filesystem | Read-only scope; CI runs 50611828602-50642746526. AHCI root_cluster < 2 masih DEFER. | VALIDATED (RO) |
| T5 | Network & drivers | Ring 0/QEMU; VirtIO-net, ARP/ICMP, DHCP/TCP scope. Bare-metal NIC, DNS/TLS, IOMMU terbuka. | VALIDATED (QEMU) |
| T6 | Display, shell & OOBE | Bare-metal USB/OOBE d20e874, v0.6.1-baremetal, Rust 1.83.0. Touch/a11y/hotplug/DPI DEFER. | VALIDATED (scope) |
| T7 | Native app ecosystem | 7a zero-abi; 7b sm lifecycle; 7c Rights/SHM; 7d monitor, term, settings, filer RO: 4/4. Closeout PR #21. | VALIDATED (4/4) |
| T8 | Windows compatibility | 8a parser + kernel `pe_test` VALIDATED. 8b-1 strict layout validator dan 8b-2 pure `no_std` mapping plan telah merged, HOST-TESTED (belum ada PE-loader QEMU/Ring 3 proof). 8b-3 NOT STARTED. 8c LOCKED (`8c-1` compiler-produced PE/imports/relocations/minimal `NTDLL` & Console I/O → `8c-2` GPU 3D + audio). No Windows app execution delivered. | 8a VALIDATED / 8b-1,8b-2 HOST-TESTED / 8b-3 NOT STARTED |
| T9 | Bare-metal drivers & IOMMU | Intel VT-d (`DMAR`) / AMD-Vi (`IVRS`) wajib aktif sebelum DMA Ring 3; fallback Ring 0 terisolasi jika BIOS/CPU target tanpa IOMMU; MSI, hardware SMP logs, driver restart tests. | PLANNED |
| T10 | Security & clean-room gate | cargo-deny dan anti-cheat-check.sh ci aktif; Miri, IPC fuzzing, full TokenID/APL/ACL belum selesai. | PLANNED |
| T11 | Daily-driver UI/UX (AURORA) | Compositor/WM matang dan Horizon Launcher; rubrik uji kuantitatif (frame-time budget, soak test memori, latensi input, crash-recovery compositor) + bukti screenshot & SHA-256. | PLANNED |
| T12 | Installer, A/B update & 1.0 | Live USB aman, anti-GleamOS, A/B rollback, reproducible build, zstd -19, SHA-256. | PLANNED |

> **CATATAN CAKUPAN / T1-T7 VALIDATED tidak menghapus utang yang secara eksplisit masih DEFER: bare-metal Rust 1.101.0 re-test, DMA/IOMMU, AHCI hardening, hardware NIC, serta accessibility/hotplug/DPI fisik. Lihat daftar DEFER pada bagian 9.**

# 4. Closeout Stage 7d & Stage 8a

## 4.1 Stage 7d - native apps 4/4 VALIDATED

| Komponen | Anchor repo | Runtime evidence / batas |
|---|---|---|
| zero-monitor | PR #12 / 1280aa7 | MONITOR: marker; self-test QEMU. |
| zero-term | PR #14 / 76779ef | TERM: marker; capability-gated runtime self-test. |
| zero-settings | PR #17 / fa06622 | SETTINGS: marker; 3 key fail-closed paths. |
| zero-filer RO | PR #20 / 88b5d60 | FILER list/stat/read + traversal, write, OOB, not-found rejection; in-memory fixture; no FAT32/AHCI/SHM integration. |

Stage 7 closeout: PR #21 (bb6c91c), CI #174 / run 51947955914, 7/7 SUCCESS. Status 4/4 berlaku untuk empat native apps pada scope runtime QEMU yang dicatat.

## 4.2 Stage 8a - Console PE32+ parser dan kernel self-test

| Checkpoint | Repo evidence | Interpretasi |
|---|---|---|
| PR #22 | docs/stage-08-console-pe-spec | Spesifikasi parser Console PE32+ merged. |
| PR #23 | crates/zero-pe @ b604dc2 | Parser #![no_std], #![forbid(unsafe_code)], MIT, publish=false, tanpa dependensi eksternal; 11/11 host tests. |
| PR #24 | pe_test.rs @ cf030bd | Kernel runtime self-test; file pe_test.rs 0 unsafe; PR CI #181 7/7; post-merge CI #184 / run `52044625745`, 7/7 SUCCESS. |
| PR #25 | docs closeout @ 6a547b8 | Closeout Stage 8a + todo sync merged; post-merge CI #186 / run `52048481829`, 7/7 SUCCESS. |

> **BUKTI RUNTIME STAGE 8A / Serial evidence mencakup FILER:, PE:, dan ZERO_BOOT_OK; QEMU 1 CPU / 1024M dan 4 CPU / 2048M; boot-test exit code 33. Atribusi CI: #184 / run `52044625745` adalah post-merge PR #24 (`cf030bd`); #186 / run `52048481829` adalah post-merge PR #25 (`6a547b8`). Keduanya 7/7 SUCCESS.**

## 4.3 Parser boundary - jangan samakan parse dengan load

- Stage 8a adalah parser header read-only/fail-closed. Parser tidak memetakan image, tidak menjalankan PE di Ring 3, tidak memuat DLL, dan tidak menyediakan Win32.
- Invarian parser: explicit little-endian; e_lfanew >= 0x40 dan checked bounds; data-directory bounds; raw section bounds; BSS diizinkan; virtual overlap ditolak; entry point wajib berada di section executable; MAX_SECTIONS = 96.
- Stage 8a API zero_pe::Pe32PlusHeader::parse() harus tetap kompatibel dan tidak diubah perilakunya oleh Stage 8b.

# 5. Stage 8b - strict PE32+ layout & minimal loader

> **STATUS IMPLEMENTASI / 8b-1 `HOST-TESTED` & 8b-2 `HOST-TESTED` — MERGED.** Validator strict layout (`8b-1`) dan pure `no_std` 4 KiB mapping plan (`8b-2`) sudah masuk `main`. Cakupan ini adalah host test dan CI repository; belum merupakan bukti PE-loader QEMU atau eksekusi Ring 3.
>
> **8b-3 `NOT STARTED`.** Integrasi PMM/VMM, pemetaan aktual, rollback transaksional, dan bukti eksekusi Ring 3 belum dimulai. [`docs/stage-08b-pe-loader-spec.md`](stage-08b-pe-loader-spec.md) tetap menjadi sumber spesifikasi Stage 8b. CI dokumentasi maupun host test bukan validasi loader runtime. Baseline, PR, dan status workflow terbaru dicatat di [`docs/REPO_STATUS_SNAPSHOT.md`](REPO_STATUS_SNAPSHOT.md).

Rancangan membatasi executable pertama pada satu x86_64 PE32+ Console image fixed-base, no imports, no relocations, no TLS, dengan target eksekusi Ring 3. Ini bukan general-purpose Windows loader.

## 5.1 ImageBase dan user virtual-address window

- ImageBase wajib 64 KiB aligned (0x10000). image_end = ImageBase.checked_add(SizeOfImage); overflow wajib gagal.
- Seluruh half-open image range [ImageBase, image_end) harus berada dalam [0x0000_0080_0000_0000, 0x0000_8000_0000_0000), yaitu user PML4 window PML4[1..256) (indeks 1-255; batas atas 256 eksklusif). PML4[0] tetap untuk kernel/bootstrap.
- Fixture pertama memakai ImageBase = 0x0000_0080_0001_0000. Tidak ada rebasing atau fallback load base tanpa perubahan spesifikasi yang direview.

## 5.2 Alignment dan ukuran header/image

- FileAlignment harus power-of-two pada rentang inklusif 512-65536; SectionAlignment harus tepat 4096.
- SizeOfHeaders harus non-zero, FileAlignment-aligned, >= akhir seluruh section table, <= ukuran file, dan <= SizeOfImage.
- SizeOfImage harus non-zero dan SectionAlignment-aligned; harus menampung virtual end tertinggi semua section. Semua arithmetic checked; overflow/truncation fail-closed.

## 5.3 Section layout

- Setiap VirtualAddress harus 4096-aligned; section tersusun strictly ascending berdasarkan VirtualAddress; virtual extent tidak boleh overlap. Hitung checked virtual end = VirtualAddress + max(VirtualSize, SizeOfRawData).
- Raw interval [PointerToRawData, PointerToRawData + SizeOfRawData) wajib berada di dalam file; semua raw interval non-empty tidak boleh overlap satu sama lain.
- BSS tetap didukung: SizeOfRawData = 0 dan VirtualSize > 0; seluruh mapped bytes BSS harus zero-filled.

## 5.4 Permission dan W^X

| Jenis section | PE characteristics | Mapping flags yang direncanakan |
|---|---|---|
| RX | MEM_READ \| MEM_EXECUTE | PRESENT \| USER_ACCESSIBLE; not writable; NX clear. |
| RO+NX | MEM_READ saja | PRESENT \| USER_ACCESSIBLE \| NO_EXECUTE; not writable. |
| RW+NX | MEM_READ \| MEM_WRITE | PRESENT \| USER_ACCESSIBLE \| WRITABLE \| NO_EXECUTE. |
| Tolak | RWX, tanpa MEM_READ, atau kombinasi lain | Fail-closed; loader tidak boleh memperlemah/memperkuat permission. |

Hardware W^X hanya boleh diklaim jika EFER.NXE tersedia dan aktif saat runtime. Jika tidak aktif, strict loader harus gagal secara fail-closed.

## 5.5 SMEP / SMAP - keputusan keamanan Stage 8b

**Keputusan: `[DEFER ke Stage 10]`.** SMEP dan SMAP bukan acceptance criteria Stage 8b-1/8b-2/8b-3. Ketersediaan dan aktivasi keduanya belum diverifikasi. CI saat ini menggunakan `-cpu qemu64` tanpa meminta atau mencatat SMEP/SMAP; blueprint tidak mengklaim fitur tersebut tersedia atau aktif pada profil itu. `EFER.NXE` tetap wajib untuk klaim W^X Stage 8b-3, tetapi NXE bukan pengganti SMEP/SMAP.

Stage 10 harus: (1) memeriksa `CPUID.(EAX=7, ECX=0):EBX[7]` untuk SMEP dan `EBX[20]` untuk SMAP pada setiap logical processor; (2) mengaktifkan dan membaca kembali `CR4.SMEP` bit 20 dan `CR4.SMAP` bit 21 pada BSP dan seluruh AP; (3) menentukan minimum hardware / kebijakan fail-closed jika fitur tidak tersedia; (4) mengaudit semua akses supervisor ke user VA dan menyediakan primitive user-memory access yang terkontrol (`STAC`/`CLAC` atau desain copy-in/copy-out setara) sebelum SMAP diaktifkan; dan (5) membuktikan dengan negative runtime tests bahwa supervisor instruction fetch / data access yang tidak sah ke halaman user benar-benar diblokir.

Keberhasilan loader Stage 8b-3 hanya membuktikan **fungsi pemuatan dan eksekusi Ring 3 pada profil uji**, bukan validasi keamanan isolasi supervisor/user secara penuh.

**Precondition keselamatan selama SMEP/SMAP di-DEFER:** jalur eksekusi 8b-3 hanya boleh berjalan melalui kernel-owned, test-only QEMU acceptance harness dan hanya boleh memuat fixture PE sintetis milik repository yang bytes serta SHA-256-nya diverifikasi CI. Dilarang menyediakan syscall/service PE loader umum, menerima path pilihan user atau byte PE dari caller, maupun mengeksekusi PE arbitrary/untrusted. Perluasan di luar satu fixture uji tepercaya diblokir sampai keputusan SMEP/SMAP Stage 10 dan kebijakan akses user-memory terkait diimplementasikan serta divalidasi. Pembatasan ini mengurangi exposure, bukan pengganti SMEP/SMAP.

**Hash fixture wajib dikunci:** selain membandingkan output generator dan fixture checked-in, test wajib memuat literal expected SHA-256 dan gagal jika digest output generator ataupun fixture berubah. Hash tidak boleh diperbarui hanya untuk menerima perubahan fixture yang tidak direview; perubahan membutuhkan review provenance/fixture tersendiri.

# 6. Stage 8b - directory profile, loader transaction & PR plan

## 6.1 Data-directory profile dan Exit ABI

- Import Directory index 1, Base Relocation index 5, dan TLS index 9 wajib kosong tepat: VirtualAddress == 0 DAN Size == 0.
- Half-zero pair ditolak. Non-zero pair ditolak; loader tidak mengabaikan atau memproses sebagian direktori tersebut. NumberOfRvaAndSizes harus > 9 agar entry TLS dapat diverifikasi.
- Seluruh data-directory array yang diklaim harus muat di SizeOfOptionalHeader.
- Executable pertama keluar melalui zero_abi::SyscallNumber::Exit = 4, dengan instruksi syscall dan RAX=4. Return normal dari entry point bukan kontrak exit.

## 6.2 Stage 8a backward compatibility

> **API COMPATIBILITY / Pertahankan zero_pe::Pe32PlusHeader::parse() dan seluruh perilaku Stage 8a. Tambahkan validator terpisah untuk Stage 8b (nama usulan validate_stage8b). Lolos parser 8a saja tidak membuat image layak di-load.**

- 11/11 host tests Stage 8a dan kernel pe_test harus tetap lulus tanpa perubahan perilaku.
- PR 8b-1 tidak boleh memasukkan strict layout rules ke jalur parse() Stage 8a; jangan mengedit docs/stage-08-console-pe-spec.md.

## 6.3 Contract urutan loader PR 8b-3

| # | Tahap | Kontrak |
|---|---|---|
| 1 | Strict validation | Tolak image invalid sebelum alokasi/mapping user pages. |
| 2 | Range check | Validasi full target range via validate_user_range + checked arithmetic. |
| 3 | Allocate | Alokasikan physical frames untuk page image 4 KiB. |
| 4 | Zero | Zero setiap frame 4 KiB penuh sebelum menyalin bytes executable. |
| 5 | Copy | Salin hanya raw slice section tervalidasi ke image offset. |
| 6 | Zero-fill | BSS dan sisa tail page/frame harus tetap nol. |
| 7 | Map | Gunakan vmm::map_4k dengan flags persis dari section permission. |
| 8 | Enter | Masuk Ring 3 dengan entry point tervalidasi, user stack valid, dan exit syscall yang ada. |

## 6.4 Failed-load rollback wajib transaksional

- Jika gagal setelah alokasi dimulai: unmap semua user mapping yang sudah terpasang; kembalikan seluruh image/data frames ke PMM setelah local invalidation dan remote TLB shootdown yang diperlukan.
- Reclaim page-table frames yang dialokasikan selama mapping gagal; tidak boleh meninggalkan intermediate table yang tidak terjangkau atau bocor.
- Jangan pernah membebaskan frame milik kernel/proses lain; tidak boleh ada image parsial yang bisa dieksekusi atau dijangkau Ring 3; preserve penyebab error asli dan laporkan rollback failure.
Catatan implementasi: vmm::unmap_4k mengembalikan physical address lama tetapi tidak membebaskan frame. PR 8b-3 harus melacak alokasi dan mapping melalui ledger rollback yang dapat diaudit, termasuk intermediate page-table frames.

**Fault-injection wajib untuk PR 8b-3:** sediakan test-only failpoint deterministik pada alokasi frame image PMM ke-N, alokasi intermediate page-table frame ke-N, dan operasi map ke-N. Uji setiap posisi kegagalan sampai skenario sukses; sertakan kegagalan terlambat setelah beberapa halaman sudah terpetakan. Untuk setiap kegagalan, buktikan semua user mapping hilang, seluruh image/page-table frame yang dialokasikan sudah kembali, `pmm.free_frames()` sama dengan baseline pra-load, tidak ada frame kernel/proses lain yang dibebaskan, error awal dipertahankan dan rollback error ditampilkan terpisah. Tambahkan serial marker khusus; jalankan bukti kernel-level pada QEMU 1 CPU/1024M dan 4 CPU/2048M. Host-model tests saja tidak cukup untuk klaim reclamation kernel.

**Provenance fixture PE:** executable pertama adalah fixture sintetis, bukan keluaran compiler aplikasi Windows umum dan bukan bukti kompatibilitas compiler. Generator Rust clean-room milik repository harus membangun PE32+ header/section sendiri dan menghasilkan stub exit minimal `mov eax, 4; syscall; ud2` sebagai byte yang ditinjau atau assembly clean-room. Simpan generator dan perintah regenerasi, toolchain ter-pinned, source/generator SHA-256, output PE SHA-256, serta lisensi/provenance. CI harus meregenerasi dan membandingkan byte/hash; test mengunci expected SHA-256 sebagai literal constant dan gagal pada setiap perubahan tak direview. Dilarang mengunduh PE pihak ketiga atau memasukkan sample proprietary. Fixture compiler-produced di masa depan wajib mencatat compiler, target triple, flags, source, dan hash secara terpisah.

# 7. Rencana PR Stage 8b & Tahap 9

## 7.1 Urutan PR Stage 8b

| PR | Scope | Acceptance gate |
|---|---|---|
| 8b-1 | Strict layout validator di zero-pe; API baru terpisah; checked arithmetic, raw/virtual overlap, directory profile, exact permission; host tests positif/negatif. | No kernel execution, no page-table mutation, no unsafe; Stage 8a API/tests tetap utuh. |
| 8b-2 | Pure no_std mapping plan deterministik: operasi page 4 KiB, source byte ranges, zero-fill ranges, exact page permissions. | Tanpa PMM/VMM dependency, physical address, allocator, unsafe, atau page-table mutation; host tests coverage dan permission derivation. |
| 8b-3 | Integrasi PMM/VMM, `vmm::map_4k`, NXE runtime check, transactional rollback, Ring 3 execution dan syscall Exit. SMEP/SMAP tetap DEFER ke T10. | QEMU 1 CPU/1024M dan 4 CPU/2048M; serial/exit proof; Nth-failure rollback fault injection; fixture generator + hashes; Stage 8a tests tetap lulus. |

> **SCOPE LOCK / DLL loading, imports/thunks/symbol resolution, relocations/rebasing, TLS initialization, Win32 GUI, map_2m untuk PE sections, dan full normal-process page-table/PML4 reaper tetap di luar loader pertama. Failed-load rollback tidak boleh ditunda.**

## 7.2 Tahap 9 - Bare-metal hardware & driver isolation

> **BLOCKER GATE 9.0 - IOMMU / Dilarang memindahkan driver DMA (NVMe, AHCI, xHCI, NIC) ke Ring 3 sebelum Intel VT-d / AMD-Vi aktif dan terbukti menolak akses DMA liar.**

- Intel path - ACPI `DMAR` and VT-d entries: checksum byte 0..length modulo 256 harus == 0; kegagalan fail-closed.

- AMD path - ACPI `IVRS` (`IVRS` signature): parser table/header dan Device Entry Blocks, validasi checksum/length/reserved fields, enumerasi IOMMU units dan device scopes. Ini masih `[DEFER]` sampai Stage 9; jangan menganggap pemeriksaan DMAR menutup AMD-Vi.
- Root Entry 128-bit aligned 4096: qword[0] bit 0=P, bits 11:1=0, bits 63:12=CTP; qword[1]=0. Context Entry 128-bit: FPD=0, T=00b, SLPTPTR, AW=010b (48-bit), DID unik per driver.
- Second-Level PTE 64-bit: bit 0 = `R`; bit 1 = `W`; bit 7 = `SP`; bits 51:12 = `ADDR`. Reserved bits wajib 0; penggunaan `SP` harus sesuai level dan ukuran halaman yang dipetakan. Unmap DMA diikuti IOTLB invalidation + fence(SeqCst) sebelum frame kembali ke PMM.
- Enumerasi PCI dipisahkan dari driver (pcid -> sm) melalui trait BlockDevice, NetDevice, InputSource, ClockSource, PixelSink. Shutdown/reboot/sleep bersih tanpa override fan/voltage.
- NVMe: SQE 64 B align(64), CQE 16 B align(16); doorbell MMIO offset `0x1000 + (2 * qid) * (4 << cap_dstrd)`; tulis SQE -> fence(Release) -> write_volatile. Jangan membuat &T/&mut T ke MMIO/DMA.
- HIPC SPSC SHM: header 16 B #[repr(C)], len <= 240 untuk zona 0x100, zero-out tail; ring align(4096), head/tail AtomicU32 cache-line-separated align(64), kapasitas power-of-two, Release/Acquire.
- Restartability: sm mencabut capability lama dan respawn driver crash tanpa reboot; anti-crash-loop menahan restart jika hidup <60 detik; kuota RAM/CPU per service.
- Fallback gate IOMMU (BIOS/CPU tanpa VT-d/AMD-Vi aktif): jika pemeriksaan ACPI `DMAR`/`IVRS` atau aktivasi hardware gagal, driver DMA wajib tetap di Ring 0 / mode read-only terisolasi dan **dilarang** dipromosikan ke Ring 3.
Exit criteria T9: stabil pada >=2 profil hardware/VM (-smp 2+); kill satu driver non-kritis secara manual -> restart bersih otomatis; bukti fail-closed untuk jalur tanpa IOMMU.

# 8. Tahap 10-12 - Security, AURORA OS & safe installer

## 8.1 Tahap 10 - Security, sandbox & clean-room

- `CapHandle` 64-bit adalah **target rancangan Stage 10**, bukan handle yang sudah diimplementasikan. Layout target: slot [15:0], generation [31:16], rights field [47:32] (16 bit), obj_tag [63:48]. Ini berbeda dari `zero_abi::Rights(u32)` (typed rights mask; saat ini `Rights::ALL = 0x3f`) dan `cap::Handle(u32)` (token generasional `[generation:16 | slot:16]` yang sudah ada di `main`). Encoding dari `Rights(u32)` ke field 16 bit wajib memakai checked conversion; dilarang truncation. Jika mask rights melebar melewati 16 bit, layout `CapHandle` harus ditinjau sebelum implementasi. Rights tetap intersection-only.
- Validasi canonical x86-64; tolak kombinasi page permission RW=1 dan NX=0 bila melanggar W^X policy.
- Model TokenID/APL/ACL fail-closed; pipeline validasi tiga arah: host tests -> Miri -> QEMU/bare-metal.
- cargo-deny dan anti-cheat-check.sh ci sudah berada di CI; ini tidak berarti Miri, fuzz IPC, atau seluruh model izin telah selesai.

## 8.2 Tahap 11 - AURORA OS visual & interaction system

> **PEMISAHAN TEGAS / AURORA OS adalah jalur UI/UX terpisah dari ZERO OS kernel. Di repo, DESIGN.md menyatakan AURORA v0.6 sebagai otoritas visual yang menggantikan palet AURORA v1.3 Warm Neutral/Terracotta/Sage. Jangan menyatukan kedua versi tersebut.**

- Split SHM/VMO pixel buffer dari HIPC DamageRect 16 B; checked_add untuk bounds; stride_bytes >= fb_w * 4.
- Compositor/WM: opaque fallback surfaces E0-E4, watchdog <1 MB; tanpa ketergantungan GPU untuk fallback dasar.
- Horizon Launcher: Alt+Space, keyboard wraparound, Game Mode; Files/Settings/Terminal/Editor sebagai aplikasi sistem.
- GOP framebuffer panic screen non-serial. Tolak WebView, ArkTS/ArkUI, Everything IPC, VCRUNTIME140.dll, dan GPLv3 binary.
- Stage 6 bare-metal gate tervalidasi pada v0.6.1-baremetal (minimal + desktop-live/OOBE/workspace switching); touch, screen reader, hotplug, DPI fisik masih belum diuji.
- Exit criteria kuantitatif T11: target frame-time stabil (<= 16,6 ms / 60 Hz atau anggaran yang didokumentasikan pada profil uji), soak test kebocoran memori compositor (nol pertumbuhan `pmm.free_frames()` drift setelah siklus buka/tutup window berulang), uji latensi input keyboard/pointer, serta simulasi crash-recovery compositor ke fallback solid `E0–E4` tanpa kernel panic.

## 8.3 Tahap 12 - Safe installer, A/B update & 1.0

- Anti-GleamOS: tidak boleh ada installer no-USB yang menyentuh SSD Windows utama (ADATA SU650 256 GB atau disk sistem aktif).
- Wajib Live USB ISO, enumerasi disk dengan serial + ukuran, konfirmasi ganda, dan mode dry-run sebelum perubahan disk.
- BootManifestHeader 64 B + Ed25519 signature 64 B; magic `b"ZEROBOOT"`, slot A/B, boot_attempts_left kembali ke 3 hanya setelah boot sehat.
- Ekspansi compatibility: `8b` strict layout/mapping plan/minimal synthetic loader -> `8c-1` compiler-produced PE32+ (relocations, import table, minimal `NTDLL` / Win32 Console I/O) -> `8c-2` GPU 3D + audio. Anti-cheat dan DRM kernel-level tidak didukung pada target 1.0.

# 9. Referensi kontrak data & layout

Nilai berikut merekam kontrak/layout target. Nilai-nilai ini adalah desain atau compile-time layout assertions, bukan bukti bahwa seluruh subsistem telah diimplementasikan atau tervalidasi.

| Struktur | Ukuran target | Offset / invariant penting |
|---|---|---|
| HipcHeader | 16 B | len offset 4; sender_id offset 12; header HIPC zone 0x100 dan payload maksimum 240 B. |
| NvmeSqe | 64 B | align(64); prp1 offset 0x18; cdw12 offset 0x30. |
| NvmeCqe | 16 B | align(16); status offset 0x0E. |
| VtdRootEntry | 16 B | 128-bit structure; root table alignment 4096 B. |
| VtdContextEntry | 16 B | 128-bit structure; per-driver DID dan second-level translation. |
| CacheAlignedIndex | 64 B alignment | AtomicU32 head/tail indices dipisahkan cache line. |
| DamageRect | 16 B | x, y, w, h sebagai u32; checked bounds sebelum compositor membaca pixel buffer. |
| BootManifestHeader | 64 B | magic 8 B; payload_sha256 offset 0x18; slot A/B dan attempts. |
| CapHandle (target T10) | 8 B | Proposed packed slot/generation/rights/obj_tag; not the current `cap::Handle(u32)`. `Rights(u32)` remains a separate policy mask; checked encoding into 16-bit rights field required. |

## 9.1 Daftar DEFER aktif

| Item | Status | Batas / alasan |
|---|---|---|
| Bare-metal USB smoke test pada Rust 1.101.0 | DEFER | Bukti bare-metal terakhir T6, v0.6.1-baremetal, Rust 1.83.0; re-test pinned toolchain belum dilakukan. |
| zero-filer write, FAT32 write, AHCI write, SHM 4096 B | DEFER | Stage 7d filer tetap read-only; power-cut test diperlukan sebelum write scope. |
| AHCI/NVMe/VirtIO-net ke Ring 3 | DEFER | Wajib menunggu Stage 9 IOMMU aktif dan tervalidasi. |
| PE strict layout / mapping plan / loader | PARTIAL: 8b-1 `HOST-TESTED`; 8b-2 `HOST-TESTED`; 8b-3 `NOT STARTED` | 8b-1 & 8b-2 merged (host tests lulus; belum ada bukti PE-loader QEMU/Ring 3). 8b-3 belum dimulai; SMEP/SMAP deferred T10; rollback fault injection + fixture provenance wajib di 8b-3. `8c-1` (compiler-produced PE/imports/relocations/minimal `NTDLL`) wajib selesai sebelum `8c-2` (GPU/audio). |
| proptest stable, cargo-deny lokal | DEFER | CI cargo-deny aktif; verifikasi lokal/proptest stable belum selesai. |
| SMEP/SMAP per-CPU CPUID/CR4 + audited STAC/CLAC user-access policy | DEFER (Stage 10) | QEMU `qemu64` CI tidak meminta/mencatat fitur; dukungan dan aktivasi belum diverifikasi. Stage 8b-3 hanya functional Ring 3 proof. |
| pcid -> sm; max_restarts -> Failed; AHCI root_cluster < 2 | DEFER | Utang Stage 7 tercatat di todo/stage-07-native-apps.md. |
| license = MIT pada crate lama | DEFER | Selaraskan saat crate/root manifest disentuh; zero-pe sudah deklarasi MIT. |
| docs/reconcile-audit-stage-0-6 @ 3eb11cc | DEFER | Branch sengaja diparkir sampai commit unik diaudit. |
| Formal verification penuh (Isabelle/HOL ala seL4) | DEFER | Bukan milestone yang sudah dipenuhi; evaluasi sebelum 1.0. |
| DSoftBus/controller navigation/smooth v0.4 daily trial | DEFER | Distraksi di luar gate aktif. |

# 10. Drop list, governance & referensi snapshot

## 10.1 DROP - tidak diadopsi

| Item | Keputusan | Alasan |
|---|---|---|
| ArkTS/ArkUI, smooth GPLv3 binary, HongMeng kernel | DROP | Tidak sesuai 100% Rust native / clean-room / MIT core. |
| Installer no-USB ala GleamOS/GleamOn | DROP | Risiko terhadap SSD Windows utama dan tidak memenuhi Anti-GleamOS. |
| Everything IPC, VCRUNTIME140.dll, Theseus SAS/SPL | DROP | Bertentangan dengan no_std, clean-room atau isolasi MMU Ring 3. |

## 10.2 Snapshot repository & CI

Rincian operasional yang cepat berubah - commit `main`, head PR, nomor/status workflow CI, dan kondisi branch - dicatat sebagai checkpoint bertanggal di [`docs/REPO_STATUS_SNAPSHOT.md`](REPO_STATUS_SNAPSHOT.md). Snapshot bukan sumber status live dan tidak boleh diperlakukan sebagai jaminan keadaan saat ini; verifikasi kondisi operasional langsung melalui GitHub sebelum keputusan merge. Aturan lifecycle snapshot, pencocokan `head_sha`, dan branch cleanup ditetapkan di [`docs/REPO_ADMINISTRATION.md`](REPO_ADMINISTRATION.md).

**PDF reproducibility — `[DEFER]`:** Pada snapshot repository yang dirujuk, direktori `docs/build/` belum ada. Pemeriksaan tree dan pencarian repository juga belum menemukan skrip render PDF, Lua filter, atau deklarasi versi Pandoc yang dipatok. Karena input build dan toolchain render belum tersedia sebagai artefak repository, PDF belum boleh diklaim reproducible. Gate ini baru dapat ditutup setelah skrip, filter, versi Pandoc, dan perintah build terdokumentasi serta tersedia di repo.


## 10.3 Source of truth & references

Authority hierarchy: (1) merged `main` source + commit; (2) merged PR/workflow/runtime evidence; (3) open PR draft for proposed future work only; (4) this Markdown as the canonical consolidated status document in `main` (PR #27 merged). The PDF is intended to be generated from this Markdown and must never be edited as an independent source; PDF reproducibility remains `[DEFER]` until the missing `docs/build/` toolchain is committed. Subsystem docs/specs remain detailed contracts; they do not override the consolidated stage status here.

[Repository utama](https://github.com/DharuWitjaksono/zero-os)

[Repository status snapshot](REPO_STATUS_SNAPSHOT.md)

[PR #24 - pe_test runtime self-test](https://github.com/DharuWitjaksono/zero-os/pull/24)

[PR #25 - Stage 8a closeout](https://github.com/DharuWitjaksono/zero-os/pull/25)

[PR #26 - Stage 8b specification](https://github.com/DharuWitjaksono/zero-os/pull/26)

[Stage 8b spec file on main](https://github.com/DharuWitjaksono/zero-os/blob/main/docs/stage-08b-pe-loader-spec.md)

[Stage 8a parser source](https://github.com/DharuWitjaksono/zero-os/blob/main/crates/zero-pe/src/lib.rs)

[Stage 8a kernel test](https://github.com/DharuWitjaksono/zero-os/blob/main/kernel/zero-kernel/src/pe_test.rs)

[AURORA v0.6 design authority](https://github.com/DharuWitjaksono/zero-os/blob/main/DESIGN.md)

[CI workflow](https://github.com/DharuWitjaksono/zero-os/blob/main/.github/workflows/ci.yml)

[Impossible OS reference](https://github.com/rizonesoft/impossible-os)

[PureDarwin reference](https://puredarwin.org/)

[Ubuntu 24.04 OVMF 4MB issue](https://github.com/hashicorp/packer-plugin-qemu/issues/217)

[OpenHarmony security research](https://blog.ostorlab.co/harmonyos-security-testing.html)

[Smooth reference (license boundaries apply)](https://github.com/fursonek/smooth)

## 10.4 Change log

v2.3 (27 Desember 2026): menyelaraskan baseline main ke 6a547b8; menutup Stage 8a sebagai VALIDATED berdasarkan PR #24/#25 dan CI #184; menambahkan Stage 8b SPEC DRAFT dari PR #26 dengan batas docs-only dan belum merged; memperbarui AURORA authority ke v0.6; menandai verifikasi ruleset sebagai REPORTED karena endpoint GitHub tidak dapat diakses independen; mencatat v2.3 sebagai handoff artifact yang belum di-commit.

### v2.4 (27 Desember 2026)

- Mengadopsi rekomendasi audit: koreksi `PML4[1..256)`, `BootInfo` v3, notasi bit VT-d yang eksplisit, pemisahan `Rights(u32)` / `cap::Handle(u32)` / target `CapHandle` 64-bit, dan catatan AMD-Vi `IVRS`.
- Stage 8b: SMEP/SMAP secara eksplisit `[DEFER ke Stage 10]`; 8b-3 merupakan functional Ring 3 proof saja sampai hardening T10 tervalidasi.
- Menambahkan acceptance fault-injection untuk rollback pada alokasi/mapping ke-N serta provenance fixture PE sintetis yang diregenerasi CI dan diverifikasi SHA-256.
- Menetapkan Markdown repo sebagai satu-satunya sumber status konsolidasi; PDF dihasilkan dari Markdown.
- Status PR/head dan hasil CI yang bersifat volatil dipindahkan ke `docs/REPO_STATUS_SNAPSHOT.md`. Tidak ada klaim Stage 8b telah diimplementasikan.
- Sinkronisasi lanjutan 27 Desember 2026: PR #27, #28, #30, dan #31 telah merged. Stage 8b-1 berstatus HOST-TESTED (20/20 host unit test; belum ada PE-loader QEMU/Ring 3 proof). Status 8b-2 diperbarui: koreksi F-01 telah dikomit pada branch PR #29 dan menunggu review; 8b-3 NOT STARTED. PDF reproducibility tetap `[DEFER]` karena `docs/build/` dan toolchain render belum tersedia.
- Sinkronisasi 27 Desember 2026 berikutnya: PR #32 (klarifikasi kontrak layout section) merged. Stage 8b-2 tetap OPEN / HOLD MERGE sampai review substansi pada head terbaru selesai. Snapshot operasional bertanggal dan SOP administrasi dipisahkan dari status arsitektur agar perubahan PR/CI tidak memaksa pembaruan blueprint setiap kali ada push.
- Sinkronisasi roadmap 27 Desember 2026: menghapus status PR/CI volatil dari badan blueprint (seluruhnya kini terpusat di `docs/REPO_STATUS_SNAPSHOT.md`); memperbarui Stage 8b-2 ke `HOST-TESTED`; memecah `8c` menjadi `8c-1` (compiler-produced PE32+, relocations, import table, minimal `NTDLL`/Console I/O) dan `8c-2` (GPU 3D + audio); menambahkan fallback gate IOMMU `T9` dan exit criteria kuantitatif `T11`.