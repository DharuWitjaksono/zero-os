# ZERO OS Repository Status Snapshot

**Observation date:** 28 December 2026  
**Repository:** DharuWitjaksono/zero-os  
**Snapshot type:** dated GitHub checkpoint, not a live dashboard. The listed zero-open-PR state was observed before documentation PR #39 was opened at 04:55 UTC on 28 December 2026. Query GitHub again before merge, release, or branch-cleanup decisions.

## 1. Main baseline

| Item | Observed state |
|---|---|
| Default branch | main |
| Main SHA | 5ba5c163f4a7c0427a466cd92aa3e557a70f8ced |
| Visibility / license | Public / MIT |
| Open pull requests | 0 |
| Open issues | 0 |
| Remote branches | 5 |
| Active main ruleset | protect-main, enforcement active |
| delete_branch_on_merge | false |
| allow_update_branch | false |
| Required approval reviews | 0 |
| Required status checks | 7 strict contexts; see Section 3 |

## 2. Recent merged changes

| PR | Merge commit | Scope | CI evidence |
|---|---|---|---|
| [#36 — Stage 8b-3 PE loader](https://github.com/DharuWitjaksono/zero-os/pull/36) | b11f0e8262a81e3fce016406c809b5df9d21137d | Kernel-owned test-only PE32+ loader, hash-locked synthetic fixture, transactional rollback ledger, nine deterministic allocation/mapping fault-injection cases, and Ring 3 exit via SyscallNumber::Exit = 4. | PR run #230 / 52169903599 on head 27bbd8e: success. Post-merge run #231 / 52171043826 on merge commit b11f0e8: success. |
| [#38 — Cross-subsystem root-cause fixes](https://github.com/DharuWitjaksono/zero-os/pull/38) | 097d08ed1d4912e6909ab9401a4c7b69e156f0d0 | Fixes covering ELF64, PMM, VMM, AHCI, SMP, x86, ABI, and Shell, as described by the merged PR. | Post-merge push run #337 / 52218227879 on 097d08e: success, 7/7 jobs. |
| [#37 — Stage 8b-3 CI and PMM/VMM tests](https://github.com/DharuWitjaksono/zero-os/pull/37) | 5ba5c163f4a7c0427a466cd92aa3e557a70f8ced | Adds Clippy coverage for pe-loader-test, a multi-word PMM exhaustion/recovery test, and a real VMM map_4k AlreadyMapped rollback check. | PR run #338 / 52221114166 on head d912037: success, 7/7 jobs. Post-merge push run #339 / 52223048031 on main 5ba5c16: success, 7/7 jobs. |

Earlier merged work remains documented in the historical change records and stage specifications. This snapshot focuses on the latest repository administration checkpoint.

## 3. Active main ruleset

Ruleset: protect-main (ID 30558850), target: default branch, enforcement: active.

Required strict status checks:

1. rust-checks
2. rg01-qemu-matrix (1, 1024M)
3. rg01-qemu-matrix (1, 2048M)
4. rg01-qemu-matrix (2, 1024M)
5. rg01-qemu-matrix (2, 2048M)
6. rg01-qemu-matrix (4, 1024M)
7. rg01-qemu-matrix (4, 2048M)

The ruleset blocks deletion and non-fast-forward updates to the protected branch. It requires zero approving reviews. Therefore, CI is mandatory but a reviewer approval is not enforced by this ruleset.

## 4. Stage 8 status

| Substage | Status | Evidence boundary |
|---|---|---|
| 8a — PE32+ parser and kernel self-test | VALIDATED | Read-only parser and kernel self-test; no general Windows runtime. |
| 8b-1 — strict layout validator | HOST-TESTED | Host unit-test coverage; does not independently prove loader execution. |
| 8b-2 — pure no_std mapping plan | HOST-TESTED | Host unit-test coverage; no independent PMM/VMM runtime proof. |
| 8b-3 — test-only kernel loader | VALIDATED (functional QEMU scope) | One repository-pinned synthetic fixture, Ring 3 exit, NXE gate, rollback fault-injection matrix, and the documented QEMU profiles. Not a general PE loader or full SMEP/SMAP validation. |
| 8c-1 — compiler-produced PE and imports | LOCKED / NOT STARTED | Compiler-produced executable, relocations, imports, and minimal NTDLL/Console I/O remain future work. |
| 8c-2 — GPU 3D and audio | LOCKED / NOT STARTED | Blocked behind 8c-1. |

Stage 8b-3 remains a constrained test harness. It does not expose a general PE-loading syscall or service and must not accept user-selected files or arbitrary PE bytes. SMEP/SMAP remain deferred to Stage 10.

## 5. Remote branch inventory

| Branch | Head SHA | Disposition |
|---|---|---|
| main | 5ba5c163f4a7c0427a466cd92aa3e557a70f8ced | Active default branch. |
| docs/reconcile-audit-stage-0-6 | 3eb11cc15e1502257ba21debb33ca8540c76f4cb | Preserve; parked historical audit branch. |
| feat/stage-08b-3-pe-loader | 27bbd8ee462b7b7c4f42d95f935d0627857d5faa | Source branch for merged PR #36; eligible for cleanup after merge evidence is retained. |
| fix/audit-elf-pmm-vmm | 3455a8a302e8cfeb8b0951002b1fdc1bd7b2a6ee | Source branch for merged PR #38; eligible for cleanup after merge evidence is retained. |
| fix/stage-08b-3-defer-ci-pmm | d91203723891495ee5881af520809cf4898c707f | Source branch for merged PR #37; eligible for cleanup after merge evidence is retained. |

Automatic branch deletion after merge is disabled. The three merged source branches remained present during this observation. Preserve docs/reconcile-audit-stage-0-6 until an explicit archive/delete decision is made.

## 6. PDF reproducibility

**DEFERRED.** The inspected repository tree does not contain a pinned Pandoc version, the required Lua filters, or a documented render script/build command. Do not describe PDF output as reproducible until the complete build inputs and command are committed.

## 7. Interpretation limits

- This is a checkpoint, not live GitHub state.
- A green workflow applies only to the exact head SHA and checks executed.
- HOST-TESTED does not prove QEMU, Ring 3, or bare-metal behavior.
- Stage 8b-3 QEMU validation is limited to the repository-pinned synthetic fixture and test harness.
- SMEP/SMAP, general PE compatibility, imports, relocations, TLS, GUI, GPU, and audio are not validated by Stage 8b-3.
- Consult [Repository Administration SOP](REPO_ADMINISTRATION.md) for merge, CI attribution, and branch lifecycle rules.
