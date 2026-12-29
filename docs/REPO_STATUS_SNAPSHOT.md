# ZERO OS Repository Status Snapshot

**Observation date:** 29 December 2026  
**Repository:** `DharuWitjaksono/zero-os`  
**Snapshot type:** dated GitHub checkpoint, not a live dashboard. Query GitHub again before merge, release, or branch-cleanup decisions.

## 1. Main baseline

| Item | Observed state |
|---|---|
| Default branch | `main` |
| Main SHA | `85581af95a5b4d7a6e463645e804c1db900c066a` |
| Visibility / license | Public / MIT |
| Open pull requests | 2 — #44 and #45 at the observation point |
| Open issues | 0 |
| Remote branches | 12 |
| Active main ruleset | `protect-main`, ID `30558850`, enforcement active |
| `delete_branch_on_merge` | `false` |
| `allow_update_branch` | `false` |
| Required approval reviews | 0 |
| Required status checks | 7 strict contexts; see Section 4 |

The repository endpoint reports two open items because it counts open pull requests as issues; the separate open-issue list contains no non-PR issues.

## 2. Recent merged changes and exact CI evidence

| PR | Merge commit | Scope | PR CI | Post-merge CI |
|---|---|---|---|---|
| [#39 — Documentation and administration standardization](https://github.com/DharuWitjaksono/zero-os/pull/39) | `fa348d3059cc45d82accc74198d07588254b1e4d` | Repository documentation and administration baseline. | #342 — PASS on head `e9acc16`. | #343 — PASS on merge commit `fa348d3`. |
| [#40 — Stage 8c-1 fixtures and directory policy](https://github.com/DharuWitjaksono/zero-os/pull/40) | `962cf709f0c4f7397063dddc8679222e1d32f62a` | Pinned compiler-produced fixture and fail-closed data-directory policy. | #344 — PASS on head `990643f`. | #345 — PASS on merge commit `962cf70`. |
| [#41 — Stage 8c-1 base relocations](https://github.com/DharuWitjaksono/zero-os/pull/41) | `2d2eee4621ac6df5b5c1fd3b310f98d8d86848c0` | ABSOLUTE/DIR64 relocation validation and application. | #346 — PASS on head `26ef444`. | #347 — PASS on merge commit `2d2eee4`. |
| [#42 — Stage 8c-1 import resolution and IAT](https://github.com/DharuWitjaksono/zero-os/pull/42) | `4acfa75d6bd20b53e1bcdf441cae189665375a78` | Allowlisted named-import resolution and IAT writing. | #348 — PASS on head `ce74269`. | #349 — PASS on merge commit `4acfa75`. |
| [#43 — Standard PR Merge SOP v1.3](https://github.com/DharuWitjaksono/zero-os/pull/43) | `85581af95a5b4d7a6e463645e804c1db900c066a` | Canonical engineering governance and concise PR template. | #351 — PASS on head `5c5840b`. | #354 — PASS on merge commit `85581af`. |

The CI runs above are bound to the listed commit SHAs. PASS means the configured job set completed successfully; it does not imply Stage 8c-1 kernel execution, which is not yet wired into the kernel.

## 3. Open pull requests at the observation point

| PR | Branch | Observed head | Last recorded PR CI | Interpretation |
|---|---|---|---|---|
| [#44 — Local pre-push checks](https://github.com/DharuWitjaksono/zero-os/pull/44) | `chore/local-pre-push-gates` | `f018dacc434da2550d90577eca533e686be6c04a` | #352 — PASS, 7/7, on that exact head. | Based on the pre-#43 main. Must be synchronized with current main and rechecked before merge. |
| [#45 — Stage 8 deferred-work ledger](https://github.com/DharuWitjaksono/zero-os/pull/45) | `docs/stage-08c1-defer-ledger` | `ecc81769cee18d612da50e873066acd14c6b79ce` | #353 — PASS, 7/7, on that exact head. | Based on the pre-#43 main. This run is not attributable to any subsequent rebased or amended head; re-run CI after synchronization. |

PR CI and post-merge push CI are separate evidence. Never reuse #352 or #353 after either PR head changes.

## 4. Active main ruleset

Ruleset: `protect-main` (ID `30558850`), target: default branch, enforcement: active.

Strict required status checks:

1. `rust-checks`
2. `rg01-qemu-matrix (1, 1024M)`
3. `rg01-qemu-matrix (1, 2048M)`
4. `rg01-qemu-matrix (2, 1024M)`
5. `rg01-qemu-matrix (2, 2048M)`
6. `rg01-qemu-matrix (4, 1024M)`
7. `rg01-qemu-matrix (4, 2048M)`

The ruleset blocks branch deletion and non-fast-forward updates to the protected default branch. It requires zero approving reviews and does not require review-thread resolution. Strict required checks are enabled.

## 5. Stage 8 status

| Substage | Status | Evidence boundary |
|---|---|---|
| 8a — PE32+ parser and kernel self-test | VALIDATED | Read-only parser and kernel self-test; no general Windows runtime. |
| 8b-1 — strict layout validator | HOST-TESTED | Host unit-test coverage; does not independently prove loader execution. |
| 8b-2 — pure no_std mapping plan | HOST-TESTED | Host unit-test coverage; no independent PMM/VMM runtime proof. |
| 8b-3 — test-only kernel loader | VALIDATED (functional QEMU scope) | One repository-pinned synthetic fixture, Ring 3 exit, NXE gate, rollback fault-injection matrix, and documented QEMU profiles. Not a general PE loader or full SMEP/SMAP validation. |
| 8c-1 — compiler-produced PE32+ and imports | PARTIALLY IMPLEMENTED / HOST-TESTED | Fixture, directory policy, relocations, and import/IAT library routines have host tests. No kernel integration, Stage 8c-1 QEMU execution, minimal NTDLL, or Console I/O validation. |
| 8c-2 — GPU 3D and audio | LOCKED / NOT STARTED | Blocked behind completion and acceptance of 8c-1. |

The existing RG-01 QEMU matrix is not an 8c-1 end-to-end test. Stage 8c-1 details and acceptance criteria are in the [specification](stage-08c-1-pe-loader-spec.md).

## 6. Remote branch inventory

| Branch | Head SHA | Disposition |
|---|---|---|
| `main` | `85581af95a5b4d7a6e463645e804c1db900c066a` | Active default branch. |
| `docs/reconcile-audit-stage-0-6` | `3eb11cc15e1502257ba21debb33ca8540c76f4cb` | Preserve; parked historical audit branch. |
| `chore/local-pre-push-gates` | `f018dacc434da2550d90577eca533e686be6c04a` | Source branch for open PR #44. |
| `docs/stage-08c1-defer-ledger` | `ecc81769cee18d612da50e873066acd14c6b79ce` | Source branch for open PR #45 at observation point. |
| `docs/merge-governance-sop-v1.3` | `5c5840b0b815323cb720a9c093813e026e08341e` | Source branch for merged PR #43; eligible for cleanup after evidence retention. |
| `docs/documentation-admin-standardization` | `e9acc16673948e3976abf303ff62f1d051974351` | Source branch for merged PR #39; eligible for cleanup after evidence retention. |
| `feat/stage-08b-3-pe-loader` | `27bbd8ee462b7b7c4f42d95f935d0627857d5faa` | Source branch for merged PR #36; eligible for cleanup after evidence retention. |
| `fix/audit-elf-pmm-vmm` | `3455a8a302e8cfeb8b0951002b1fdc1bd7b2a6ee` | Source branch for merged PR #38; eligible for cleanup after evidence retention. |
| `fix/stage-08b-3-defer-ci-pmm` | `d91203723891495ee5881af520809cf4898c707f` | Source branch for merged PR #37; eligible for cleanup after evidence retention. |
| `feat/stage-08c-1-fixtures-dir-policy` | `990643fb5f14764b6a854f7f5ac063bbde818bc3` | Source branch for merged PR #40; eligible for cleanup after evidence retention. |
| `feat/stage-08c-1-base-relocations` | `26ef44414a67a349f1f0b8f14994074d337b2cc9` | Source branch for merged PR #41; eligible for cleanup after evidence retention. |
| `feat/stage-08c-1-import-iat` | `ce74269991ef77226663f771a91a83fda57732c9` | Source branch for merged PR #42; eligible for cleanup after evidence retention. |

Automatic source-branch deletion is currently disabled. Do not delete `docs/reconcile-audit-stage-0-6`; it remains parked.

## 7. PDF reproducibility

**DEFERRED.** The inspected repository tree does not contain a pinned Pandoc version, the required Lua filters, or a documented render script/build command. Do not describe PDF output as reproducible until the complete build inputs and command are committed.

## 8. Interpretation limits

- This is a dated checkpoint, not a live dashboard.
- A green workflow applies only to the exact head SHA, event, and checks executed.
- HOST-TESTED does not prove QEMU, Ring 3, or bare-metal behavior.
- Stage 8b-3 QEMU validation is limited to the repository-pinned synthetic fixture and test harness.
- Stage 8c-1 has not been validated through kernel execution or a dedicated QEMU end-to-end path.
- SMEP/SMAP, general PE compatibility, TLS, GUI, GPU, and audio are not validated by the Stage 8b-3 or Stage 8c-1 host-test evidence.
- Consult [Repository Administration SOP](REPO_ADMINISTRATION.md) for merge, CI attribution, and branch lifecycle rules.
