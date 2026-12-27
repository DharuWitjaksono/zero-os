# Stage 8 — Windows Compatibility Layer (LOCKED)

## Stage 8a — Console PE32+ parser: VALIDATED

**Checkpoint:** `main @ cf030bd8fcb3f4cb7d2212a3f44da690968ff3d3`.

- PR #22, `docs/stage-08-console-pe-spec`: **MERGED**.
- PR #23, `zero-pe` crate: **MERGED** at `b604dc2`; `#![no_std]`, `#![forbid(unsafe_code)]`; 11/11 unit tests passed in `rust-checks` job `160654336598`.
- PR #24, `pe_test` kernel self-test: **MERGED** at `cf030bd`; `pe_test.rs` contains 0 `unsafe`. CI #181: 7/7 SUCCESS. QEMU serial evidence includes `FILER:`, `PE:`, and `ZERO_BOOT_OK`; boot test exit code `33` at `1 CPU / 1024M` and `4 CPU / 2048M`.
- `zero-pe`: **VALIDATED** in `main @ cf030bd`.
- Post-merge CI run #184: **7/7 SUCCESS** (run ID `52044625745`).

## Stage 8b — SPEC DRAFT / NO IMPLEMENTATION

Specification: [Stage 8b PE Loader Spec](../docs/stage-08b-pe-loader-spec.md) — **SPEC DRAFT**; no Stage 8b implementation exists yet. The implementation and following items remain deferred:
- SMEP/SMAP enforcement and per-CPU CPUID/CR4 validation are explicitly deferred to Stage 10; Stage 8b-3 is functional loader validation only, not the final hardware isolation security gate.
- Stage 8b-3 must include Nth-allocation / Nth-mapping rollback fault injection and reproducible clean-room synthetic PE fixture provenance (generator + hashes).

- PE loader implementation.
- Validation of consistency among `SectionAlignment`, `FileAlignment`, `SizeOfImage`, and `SizeOfHeaders` (Stage 8b / loader PR).
- `proptest` stable.
- Local `cargo-deny` verification.
- Bare-metal Rust `1.101.0` re-test.
- Stage 9: BIOS `AMD-Vi` availability/configuration check.

## Repository housekeeping

- Stale branches `feat/stage-08-zero-pe` and `feat/stage-08-pe-test` were still present at closeout inspection; deletion is **pending manual removal**.
- `docs/reconcile-audit-stage-0-6` remains out of scope and untouched.

## Still locked

- `NTDLL` / Win32 subset to run Windows apps and games.
- GUI, GPU, and audio support.
- Execution of Windows PE binaries in Ring 3.
- Release-image packaging and *What Works Today* / *Known Issues* notes.
