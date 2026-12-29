# Stage 8c-1 — Compiler-Produced PE32+ and Imports

**Status:** SPECIFIED; partially IMPLEMENTED and HOST-TESTED in the `zero-pe` library. Kernel integration and Stage 8c-1 QEMU execution are NOT VALIDATED.

## 1. Purpose and boundary

Stage 8c-1 adds a constrained compiler-produced x86-64 PE32+ Console profile to the existing Stage 8a parser and Stage 8b test-only loader work. It is not a general Windows loader and must not broaden the Stage 8b-3 test harness into an arbitrary-image execution service.

This specification describes the current host-side contract and the acceptance work still required before kernel integration.

## 2. Compiler-produced fixture

The checked-in fixture is:

- Source: `crates/zero-pe/fixtures/stage8c_hello.rs`
- Binary: `crates/zero-pe/fixtures/stage8c_hello.exe`
- Target recorded in the source build command: `x86_64-pc-windows-msvc`
- Profile: `no_std`, `no_main`, no CRT; PE32+ Console subsystem.
- Recorded linker arguments include `/SUBSYSTEM:CONSOLE`, `/ENTRY:mainCRTStartup`, `/NODEFAULTLIB`, `/BASE:0x8000000000`, `/FIXED:NO`, `/DYNAMICBASE`, `/DEBUG:NONE`, and `/TIMESTAMP:0`.
- Recorded fixture length: 2,560 bytes.
- Canonical build host: CI `ubuntu-24.04` (`rustc 1.101.0`, commit `4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25`, cross-compiling `x86_64-pc-windows-msvc`).
- Recorded SHA-256: `53259f6740e2bc6165370df8bc879c480e5afd8731e564761467d5559190cef7`.

The length and digest are declared in `crates/zero-pe/src/fixture_8c.rs`; the source comment records the build command. The exact rustc version is not currently pinned in that source record and remains tracked in the [global deferred-work ledger](../todo/DEFERRED_WORK.md). Do not regenerate or replace the fixture without preserving its source, exact compiler/toolchain version, target, full flags, license, generator/build procedure, output size, and hash.

The current fixture reports ImageBase `0x0000_0080_0000_0000`, SectionAlignment 4096, FileAlignment 512, and Console subsystem 3. It contains a base-relocation directory at RVA `0x3000`, size `0x0c`, and no import directory. Import-resolution tests use a separate synthetic host-test buffer; they do not prove that the pinned executable currently imports a DLL.

## 3. Data-directory policy

`parse_stage8c_directories()` is a separate fail-closed contract; it does not change the Stage 8a parser or Stage 8b strict-layout API.

- `NumberOfRvaAndSizes` must be at least 10 so the TLS directory entry is inspected.
- Only `IMAGE_DIRECTORY_ENTRY_IMPORT` (index 1) and `IMAGE_DIRECTORY_ENTRY_BASERELOC` (index 5) may be non-empty.
- TLS (index 9) and every other unsupported data directory must be empty.
- Half-zero directory pairs are rejected.
- Every allowed non-empty directory must fit inside `SizeOfImage` and be wholly contained in a section.
- Arithmetic overflow, truncated optional-header directory arrays, and unmapped directory ranges fail closed.

## 4. Base-relocation contract

`validate_base_relocations()` and `apply_base_relocations()` support:

- `IMAGE_REL_BASED_ABSOLUTE` (type 0) as a padding/no-op entry.
- `IMAGE_REL_BASED_DIR64` (type 10) as a 64-bit relocation.

The complete relocation directory is validated before the target image is mutated. Unsupported relocation types, malformed/truncated blocks, invalid target ranges, RVA overflow, and relocated-value underflow/overflow return explicit errors. The relocation delta is computed in signed 128-bit arithmetic so positive and negative base deltas are checked.

## 5. Import and IAT contract

`validate_imports()` and `resolve_imports()` support a deliberately limited allowlist-based named-import profile:

- Parse import descriptors, the Import Lookup Table (ILT), and the Import Address Table (IAT).
- Require non-zero ILT and IAT RVAs for each descriptor.
- Require bounded, NUL-terminated ASCII DLL and symbol names.
- Limit each name to 256 bytes, excluding its NUL terminator.
- Match DLL names case-insensitively and symbols against an explicit allowlist mapping `(DLL, symbol)` to a resolved address.
- Reject ordinal imports (PE32+ thunk bit 63) and unknown DLLs or symbols.
- Validate all descriptors and thunk slots before writing IAT addresses.
- Resolve imports before sealing IAT pages read-only and non-executable (RO+NX).

This is not a general DLL loader, API-set resolver, ordinal resolver, or Win32 implementation.

## 6. Current evidence and validation boundary

The fixture policy, relocation routines, and import routines are part of the no_std `zero-pe` crate and include host unit tests. The repository CI Rust-check job runs the workspace host test suite. The RG-01 QEMU matrix is a general boot/desktop acceptance matrix; it does not execute this Stage 8c-1 relocation/import path through the kernel.

Therefore:

- **IMPLEMENTED:** the described `zero-pe` fixture, policy, relocation, and import/IAT library routines exist.
- **HOST-TESTED:** the corresponding host unit-test scope is exercised by the repository Rust-check job.
- **NOT VALIDATED:** kernel integration, Ring 3 execution of the Stage 8c-1 compiler fixture, NTDLL behavior, Win32 Console I/O, and Stage 8c-1 QEMU end-to-end execution.

Do not promote the host-test result or the unrelated RG-01 QEMU boot matrix into a Stage 8c-1 runtime-validation claim.

## 7. Remaining acceptance gates

Before declaring Stage 8c-1 complete:

1. Review and preserve the compiler-fixture provenance, including the exact compiler version and reproducible generation command.
2. Implement the minimal NTDLL and Win32 Console I/O contract as a separately scoped change.
3. Integrate the constrained fixture, relocation processing, and allowlisted imports into the intended kernel/user execution path without accepting arbitrary caller-supplied PE bytes.
4. Close D1 and D2 in the PR that makes their respective functions reachable from the active kernel execution path.
5. Demonstrate successful compiler-fixture execution and exact negative/failure behavior in a dedicated QEMU end-to-end gate.
6. Apply final memory protections so executable sections are RX, writable data/IAT are RW+NX during required mutation and RO+NX after import resolution, and no page is RWX.
7. Record precisely what is HOST-TESTED and what is QEMU/Ring 3 VALIDATED.

Stage 8c-2 remains locked until these Stage 8c-1 gates are satisfied.
