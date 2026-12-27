# Stage 8a — Console PE32+ Parser Spec (`zero-pe`)

- **Status:** `IMPLEMENTED / VALIDATED` in `main`.
- **Baseline:** `main` @ `cf030bd8fcb3f4cb7d2212a3f44da690968ff3d3` (PR #22, #23, and #24 merged; post-merge CI #184 7/7 SUCCESS, run ID `52044625745`).
- **Implementation:** PR #23 merged at `b604dc2`; `zero-pe` is `#![no_std]` and `#![forbid(unsafe_code)]`, with 11/11 unit tests passing in `rust-checks` job `160654336598`.
- **Kernel self-test:** PR #24 merged at `cf030bd`; `pe_test.rs` has 0 `unsafe`; CI #181 7/7 SUCCESS. Serial marker evidence: `FILER:` + `PE:` + `ZERO_BOOT_OK`, exit code `33`, at QEMU `1 CPU / 1024M` and `4 CPU / 2048M`.

## 1. Clean-Room Boundary
- Spesifikasi murni mengacu pada format biner PE/COFF (Microsoft PE Format Specification / WDK Docs) dan perilaku black-box (`LiberNT`, `Wine`).
- **Dilarang** menyalin, mendekompilasi, atau melakukan code laundering dari source proprietary, GPL, atau LGPL.
- **Catatan hygiene PR kode `crates/zero-pe/Cargo.toml`:** wajib cantumkan `publish = false` dan `license = "MIT"` sejak commit pertama, serta jalankan `cargo fmt --all -- --check` di lokal sebelum push.

## 2. Scope Minimum PR Kode Pertama (`zero-pe`)
Parser **read-only & fail-closed** untuk header PE32+ (`x86_64` Console):
- DOS header (`MZ`, magic `0x5A4D`, `e_lfanew` di offset `0x3C`).
- PE signature (`PE\0\0`, 4 byte).
- COFF File Header (20 byte): `Machine == 0x8664` (`AMD64`), `NumberOfSections`, `SizeOfOptionalHeader`.
- Optional Header PE32+: magic `0x020B`, `AddressOfEntryPoint`, `Subsystem == 3` (`IMAGE_SUBSYSTEM_WINDOWS_CUI`), `NumberOfRvaAndSizes`.
- Section Table (40 byte per entry): validasi batas file, rentang virtual, overlap, dan permission `IMAGE_SCN_MEM_EXECUTE` (`0x2000_0000`).
- Import Directory (`DataDirectory[1]`): opsional / bounds-checked; **tidak** memuat DLL atau menyelesaikan thunk pada tahap ini.

## 3. Lima Invariant Wajib PE32+ (Fail-Closed)
1. **`#![forbid(unsafe_code)]` & little-endian eksplisit:**
   Parse seluruh field menggunakan `from_le_bytes` dan slice bounds. Nol `unsafe`, nol pointer cast, nol `transmute` dari buffer eksternal.
2. **Validasi `e_lfanew` & overflow:**
   `e_lfanew` (`u32` di offset `0x3C`) wajib `>= 0x40`, dan `checked_add` terhadap `PE\0\0` (`4 B`) + COFF Header (`20 B`) + `SizeOfOptionalHeader` wajib `<= buf.len()`.
3. **Bounds `DataDirectory`:**
   Jangan langsung mengindeks Import Directory (index `1`) tanpa memastikan `NumberOfRvaAndSizes > 1` **dan** `SizeOfOptionalHeader` cukup menampung seluruh byte sampai akhir entry tersebut. Nilai `VirtualAddress == 0 || Size == 0` berarti "no imports" (valid), bukan otomatis corrupt.
4. **Aturan Section & Entry Point:**
   - Jika `SizeOfRawData > 0`, wajib `PointerToRawData.checked_add(SizeOfRawData) <= buf.len()`.
   - Izinkan BSS (`SizeOfRawData == 0 && VirtualSize > 0`).
   - Tolak overlap rentang virtual antar section.
   - Pastikan `AddressOfEntryPoint` jatuh di dalam section yang memiliki flag `IMAGE_SCN_MEM_EXECUTE` (`0x2000_0000`).
5. **Error eksplisit (no silent fallback):**
   Semua pelanggaran mengembalikan varian `PeError` eksplisit (dilarang clamp, silent zero-fill, atau `unwrap_or(0)`).

## 4. Negative Test Matrix Wajib (Host Unit Tests)
Minimal 1 fixture PE32+ Console valid + negative tests berikut:
- Buffer kosong / truncated di tiap batas header (DOS, PE, COFF, Optional, Section Table).
- Bad DOS magic (`!= 0x5A4D`), bad PE signature (`!= PE\0\0`), bad Optional magic (`!= 0x020B`).
- `Machine != 0x8664` dan `Subsystem != 3`.
- `e_lfanew < 0x40` dan `e_lfanew` overflow (`u32::MAX` / melewati `buf.len()`).
- `SizeOfOptionalHeader` lebih kecil dari jumlah `DataDirectory` yang diklaim `NumberOfRvaAndSizes`.
- `PointerToRawData + SizeOfRawData` overflow / out-of-bounds.
- Section virtual range overlap antar dua section.
- `AddressOfEntryPoint` berada di luar semua section executable (`IMAGE_SCN_MEM_EXECUTE`).
- Fixture valid tanpa Import Directory (`VirtualAddress == 0, Size == 0`) harus **PASS**.
- Fixture valid dengan section BSS (`SizeOfRawData == 0 && VirtualSize > 0`) harus **PASS**.

## 5. Locked `[DEFER]` di Luar Stage 8a
- Eksekusi binary PE di Ring 3.
- Syscall `NTDLL` / subset Win32.
- GUI, GPU, dan audio.
- Branch `docs/reconcile-audit-stage-0-6`.
- Validasi konsistensi `SectionAlignment` / `FileAlignment` / `SizeOfImage` / `SizeOfHeaders` dan PE loader (Stage 8b).
- `proptest` stable, `cargo-deny` lokal, dan bare-metal Rust `1.101.0` re-test.
- Stage 9 BIOS `AMD-Vi` check.

## 6. Closeout Checkpoint
- PR #22 (`docs/stage-08-console-pe-spec`): **MERGED**.
- PR #23 (`zero-pe` crate): **MERGED** (`b604dc2`; `#![no_std]`, `#![forbid(unsafe_code)]`, 11/11 unit tests).
- PR #24 (`pe_test` kernel self-test): **MERGED** (`cf030bd`; CI #181 7/7 SUCCESS; QEMU markers and exit evidence as recorded above).
- `zero-pe`: **VALIDATED** at `main @ cf030bd`.
- Post-merge CI #184: **7/7 SUCCESS**, run ID `52044625745`.
