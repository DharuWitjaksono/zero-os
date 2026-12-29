# Stage 8 — Windows Compatibility

Stage 8 is incremental and scope-controlled. The completed milestones do not imply general Windows application compatibility.

## Stage 8a — Console PE32+ parser: VALIDATED

The read-only PE32+ parser and kernel self-test are merged. The parser is no_std, forbids unsafe code, and has host tests plus kernel/QEMU self-test evidence. It does not load a PE image into Ring 3, resolve imports, process relocations, initialize TLS, or provide Win32.

See [Stage 8a specification](../docs/stage-08-console-pe-spec.md).

## Stage 8b — strict layout, mapping plan, and test-only loader

| Substage | Status | Evidence boundary |
|---|---|---|
| 8b-1 — strict layout validator | HOST-TESTED | Separate validator and host-test coverage. |
| 8b-2 — pure no_std mapping plan | HOST-TESTED | Deterministic 4 KiB plan; no PMM/VMM mutation in the pure planning layer. |
| 8b-3 — kernel-owned PE loader | VALIDATED (functional QEMU scope) | One hash-locked synthetic fixture, EFER.NXE check, rollback ledger, deterministic allocation/mapping fault injection, Ring 3 execution, and Exit syscall path. |

PR #36 delivered the kernel-owned test harness and nine deterministic failure cases covering image allocation, intermediate page-table allocation, and leaf mapping. PR #37 added Clippy coverage for the pe-loader-test feature, multi-word PMM exhaustion/recovery, and a real VMM AlreadyMapped rollback check. The exact merge and CI evidence is recorded in the [Repository Status Snapshot](../docs/REPO_STATUS_SNAPSHOT.md).

### Stage 8b safety boundary

- The harness may execute only the repository-pinned synthetic fixture.
- Do not expose a general PE-loading syscall or service.
- Do not accept arbitrary or caller-supplied PE bytes.
- EFER.NXE is required for the W^X claim.
- SMEP/SMAP remain explicitly deferred to Stage 10.
- Stage 8b-3 is functional loader validation, not complete supervisor/user isolation security validation.

See [Stage 8b specification](../docs/stage-08b-pe-loader-spec.md).

## Stage 8c-1 — compiler-produced PE32+ and imports

**Status: PARTIALLY IMPLEMENTED / HOST-TESTED. Kernel integration and Stage 8c-1 QEMU execution are NOT VALIDATED.**

The implemented `zero-pe` library scope currently includes:

- A compiler-produced PE32+ Console fixture and a fail-closed data-directory policy that permits only import and base-relocation directories to be non-empty; TLS and other unsupported directories are rejected.
- Base-relocation validation/application for ABSOLUTE padding and DIR64 fixups.
- Allowlist-based named import resolution and IAT population; ordinal imports are rejected.
- Host-side tests for positive and negative directory, relocation, and import cases.

The checked-in fixture currently contains a base-relocation directory but no import directory. Import resolver behavior is tested using a separate synthetic host-test buffer. The current CI QEMU matrix is the general RG-01 boot matrix; it does not validate Stage 8c-1 kernel execution.

See the [Stage 8c-1 specification](../docs/stage-08c-1-pe-loader-spec.md). Minimal NTDLL/Console I/O, kernel integration, and a dedicated QEMU end-to-end gate remain outstanding.

## Remaining locked milestone

- **8c-2:** GPU 3D and audio support, after all Stage 8c-1 implementation, integration, provenance, and runtime-acceptance gates are satisfied.
- Broader PE execution, arbitrary images, GUI support, and production compatibility remain out of scope.
- Full process teardown/reaping may be handled in a later lifecycle milestone; failed-load rollback remains mandatory.

## Cross-stage deferred work

The canonical [global deferred-work ledger](DEFERRED_WORK.md) tracks D1/D2 and all other open [DEFER] items. Do not duplicate branch inventories or live pull-request state in this stage tracker.
