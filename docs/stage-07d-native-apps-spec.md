# Stage 7d — Native Apps Specification & Dependency Audit

**Status:** `VALIDATED — 4/4 native apps (zero-monitor, zero-term, zero-settings, zero-filer RO fixture) VALIDATED in QEMU`
**Baseline:** `main` at `88b5d60` (Stage 7a `1980c0d`, 7b `5197256`, 7c `bcd8d87`, 7d spec `f5c7558`, `zero-monitor` `a1b3066`/`1280aa7`, `zero-term` `60cd15d`/`76779ef`, `zero-settings` `ed2a33e`/`fa06622`, `zero-filer` RO `5b17dda`/`88b5d60`).
**Scope:** Kontrak spesifikasi dan dependensi sebelum implementasi crate native app (`zero-monitor`, `zero-term`, `zero-settings`, `zero-filer`). Tidak mengubah source code maupun item `[DEFER]`.

---

## 1. Kontrak Fondasi yang Sudah Tersedia (`zero-abi` / `hipc` / `cap` / `shm` / `sm`)

- **`zero-abi` (`#![forbid(unsafe_code)]`, `#![no_std]`):**
  - `ABI_PROTOCOL_VERSION = 1` (fail-closed version check)
  - `HipcHeader` (16 B, `HIPC_MAGIC`, `TLS_IPC_SIZE = 0x100`, `HIPC_MAX_HANDLES = 8`, `HIPC_MAX_INLINE_DATA = 208`)
  - `ShmHeader` (24 B, `SHM_MAGIC`, `SHM_PAGE_SIZE = 4096`, `SECTOR_SIZE_512 = 512`)
  - `#[repr(transparent)] pub struct Rights(u32)` (`NONE`, `READ`, `WRITE`, `DUPLICATE`, `TRANSFER`, `SIGNAL`, `WAIT`, `ALL = 63`)
  - `SyscallNumber` (`Ping = 1`, `Report = 2`, `ValidateUserPtr = 3`, `Exit = 4`, `GetRing3IrqCount = 5`)
  - `AbiError` (termasuk `InvalidRightsMask = -12`)
- **`sm`:** `ServiceRegistry`, `ServiceManifest`, `ServiceLifecycle` (`requires_dma = true` ditolak fail-closed tanpa IOMMU).
- **`shm`:** `ShmPage` (`align(4096)`) dengan guard `object_id == 0`, bounds/overflow check, dan verifikasi `Rights::READ` / `Rights::WRITE`.

> **Catatan sumber eksternal:** File `zero_os_prototype.html` belum berada di dalam repository; spesifikasi di bawah mengikuti kontrak live `zero-abi`, `DESIGN.md` (`AURORA v0.6`), dan `docs/MASTER_PLAN_v2.1.md`.

---

## 2. Matriks Spesifikasi Per Aplikasi

| App | Peran Inti | `HIPC` (`0x100`) | `SHM` (`4096 B`) | `Rights` Minimal | `sm` Lifecycle | Status Implementasi |
| --- | --- | --- | --- | --- | --- | --- |
| **`zero-monitor`** | Telemetri read-only: CPU online, PMM/RAM, daftar service `sm`, uptime/IRQ count | Query/response read-only | Tidak perlu | `READ` (+ `SIGNAL`/`WAIT` jika event polling) | `requires_dma = false` | **VALIDATED** (`1280aa7`, PR #12) |
| **`zero-term`** | Terminal teks & command parser lokal | Input key/line & output line events | Opsional untuk scrollback besar | `READ \| WRITE` (dari `CapTable` kernel) | `requires_dma = false` | **VALIDATED** (`76779ef`, PR #14) |
| **`zero-settings`** | Pengaturan tampilan (`Light`/`Dark`/`Opaque`), a11y, info sistem | Config get/set berbasis key | Tidak perlu | `READ \| WRITE` (terbatas pada namespace config) | `requires_dma = false` | **VALIDATED** (`fa06622`, PR #17; CI `51913973715` 7/7) |
| **`zero-filer`** | Browser file & metadata read-only (fixture in-memory) | Kontrol `list` / `stat` / `open` | `[DEFER: tahap integrasi FAT32/AHCI]` (`ShmHeader` + window `SECTOR_SIZE_512`) | `READ` (RO dulu; `WRITE` `[DEFER]`) | `requires_dma = false` (client storage service) | **VALIDATED** (`88b5d60`, PR #20; CI `51945999542` 7/7) |

---

## 3. Dependensi & Urutan Implementasi yang Direkomendasikan

1. **`zero-monitor` (Urutan 1 — paling ringan):**
   - Pure `#![no_std]` + `#![forbid(unsafe_code)]` host-testable model dulu.
   - Tidak bergantung pada VFS, write storage, atau DMA.
   - Membutuhkan definisi command ID read-only di `zero-abi` (atau sub-modul app protocol) sebelum wiring ke `sm` / kernel telemetry.
2. **`zero-term` (Urutan 2):**
   - Bergantung pada kontrak console I/O buffer & integrasi input dari `zero-shell`.
   - Tidak membutuhkan akses storage/DMA.
3. **`zero-settings` (Urutan 3):**
   - Bergantung pada kontrak tema/profil `zero-shell` (`ShellTheme`, `Appearance`, OOBE profile).
   - Persistensi disk tetap `[DEFER]` sampai storage write aman.
4. **`zero-filer` (Urutan 4 — Read-Only dulu):**
   - Bergantung pada kontrak VFS/storage read-only di atas `shm`.
   - **`ahci` tetap Ring 0** sampai IOMMU (`AMD-Vi` / `Intel VT-d`, Stage 9) aktif dan terverifikasi.

---

## 4. Batas Keamanan & Item `[DEFER]` yang Tetap Terkunci

- Seluruh domain logic native app wajib `#![no_std]`, `#![forbid(unsafe_code)]`, dan host-testable (`cargo test`).
- Tidak ada migrasi driver DMA (`ahci` / `nvme` / `virtio-net`) ke Ring 3 sebelum **Stage 9 IOMMU**.
- Item `[DEFER]` yang tetap tidak disentuh:
  - `pcid` (pemisahan PCI enumeration → `sm`)
  - `max_restarts → Failed` runtime self-test di `sm_test.rs`
  - Bare-metal USB smoke test pada Rust `1.101.0`
  - `ahci root_cluster < 2` hardening
