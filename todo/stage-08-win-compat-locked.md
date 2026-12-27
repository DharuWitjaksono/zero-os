# Stage 8 — Windows Compatibility Layer (LOCKED)

## Stage 8a — Console PE32+ parser: VALIDATED

**Checkpoint:** `main @ cf030bd8fcb3f4cb7d2212a3f44da690968ff3d3`.

- PR #22, `docs/stage-08-console-pe-spec`: **MERGED**.
- PR #23, `zero-pe` crate: **MERGED** at `b604dc2`; `#![no_std]`, `#![forbid(unsafe_code)]`; 11/11 unit tests passed in `rust-checks` job `160654336598`.
- PR #24, `pe_test` kernel self-test: **MERGED** at `cf030bd`; `pe_test.rs` contains 0 `unsafe`. CI #181: 7/7 SUCCESS. QEMU serial evidence includes `FILER:`, `PE:`, and `ZERO_BOOT_OK`; boot test exit code `33` at `1 CPU / 1024M` and `4 CPU / 2048M`.
- `zero-pe`: **VALIDATED** in `main @ cf030bd`.
- Post-merge CI run #184: **7/7 SUCCESS** (run ID `52044625745`).

## Stage 8b — PARTIAL (8b-1 HOST-TESTED / 8b-2 HOST-TESTED / 8b-3 NOT STARTED)

Specification: [Stage 8b PE Loader Spec](../docs/stage-08b-pe-loader-spec.md).
- **8b-1 (strict layout validator):** **HOST-TESTED** — PR #28 merged (`main @ 36065bf`, 20/20 `zero-pe` host unit tests; no PE-loader QEMU/Ring 3 proof).
- **8b-2 (pure `no_std` mapping plan):** **HOST-TESTED** — PR #29 merged (`main @ f162e42`, including F-01 fix `43b4a3a`; post-merge CI #222 `SUCCESS`; no PE-loader QEMU/Ring 3 proof).
- **8b-3 (PMM/VMM loader & Ring 3 test):** **NOT STARTED**.

Remaining items and deferred gates:
- SMEP/SMAP enforcement and per-CPU CPUID/CR4 validation are explicitly deferred to Stage 10; Stage 8b-3 is functional loader validation only, not the final hardware isolation security gate.
- Stage 8b-3 must include Nth-allocation / Nth-mapping rollback fault injection and reproducible clean-room synthetic PE fixture provenance (generator + hashes).
- Section 2.4 hardening clarifications for 8b-3: PE headers unmapped (`VirtualAddress >= align_up(SizeOfHeaders, 4096)`), `PointerToRawData >= SizeOfHeaders` & `% FileAlignment == 0` when `SizeOfRawData > 0`, skip empty sections, and reject `VirtualSize == 0 && SizeOfRawData > 0` fail-closed (F-01).
- PE loader implementation (8b-3).
- `proptest` stable.
- Local `cargo-deny` verification.
- Bare-metal Rust `1.101.0` re-test.
- Stage 9: BIOS `AMD-Vi` availability/configuration check and fail-closed fallback gate when IOMMU is unavailable.

## Repository housekeeping

- Previously merged source branches (PR #23, #24, #25, #29, #30, #31, #32, #33, and #34) have been deleted on `origin`.
- Preserve `docs/reconcile-audit-stage-0-6` for PR #1 (closed without merge) until an explicit archive/delete decision is made.
- `docs/reconcile-audit-stage-0-6` remains out of scope and untouched.

## Still locked

- `8c-1`: Compiler-produced PE32+, relocations, import table, and minimal `NTDLL` / Win32 Console I/O subset.
- `8c-2`: GUI, GPU 3D, and audio support.
- Execution of Windows PE binaries in Ring 3 beyond the Stage 8b-3 synthetic fixture.
- Release-image packaging and *What Works Today* / *Known Issues* notes.
