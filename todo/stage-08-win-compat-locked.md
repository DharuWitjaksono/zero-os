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

## Remaining locked milestones

- **8c-1:** compiler-produced PE32+, relocations, import resolution, minimal NTDLL, and Win32 Console I/O.
- **8c-2:** GPU 3D and audio support, after 8c-1.
- Broader PE execution, arbitrary images, GUI support, and production compatibility remain out of scope.
- Full process teardown/reaping may be handled in a later lifecycle milestone; failed-load rollback remains mandatory.

## Repository housekeeping

- Preserve docs/reconcile-audit-stage-0-6. It remains parked and out of scope.
- Source branches for merged PRs #36, #37, and #38 were still present at the 28 December 2026 checkpoint. See the snapshot for their exact heads.
- Do not delete a branch until its merged PR and post-merge CI evidence have been verified.
