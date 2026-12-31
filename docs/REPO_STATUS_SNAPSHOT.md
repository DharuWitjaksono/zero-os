# ZERO OS Repository Status Snapshot

**Observation date:** 31 December 2026 (UTC)  
**Repository:** `DharuWitjaksono/zero-os`  
**Snapshot type:** dated GitHub checkpoint, not a live dashboard. Query GitHub again before merge, release, or branch-cleanup decisions.

## 1. Main baseline

| Item | Observed state |
|---|---|
| Default branch | `main` |
| Main SHA | `3dbfaa5ee277c482bbd11ec91841a625d10c32c9` |
| Commit count | NOT RE-VERIFIED — the live repository/PR/Actions metadata inspected for this refresh exposes the current head but not the branch-history total. The previously expected count of 178 is not asserted as independently verified here. |
| Visibility / license | Public / MIT (repository metadata; re-check for legal decisions) |
| Open pull requests | 0 (GitHub open-PR search, re-queried for this snapshot) |
| Retained historical branch | `docs/reconcile-audit-stage-0-6` — confirmed present; do not delete |
| Latest verified post-merge workflow | CI #378 — PASS, 7/7, push workflow on `main` at `3dbfaa5`; run [52824621793](https://github.com/DharuWitjaksono/zero-os/actions/runs/52824621793) |

The #378 `rust-checks` log independently records `origin/main` at `3dbfaa5ee277c482bbd11ec91841a625d10c32c9` and the checked-out `HEAD` at the same SHA. The seven successful jobs were `rust-checks` and the six RG-01 QEMU matrix targets.

The remote branch check above confirms the specifically retained historical branch only. It is not a complete remote-branch inventory. Repository ruleset settings and open-issue count were not re-queried and are intentionally not asserted.

## 2. Recent merged changes and exact CI evidence

| PR | Merge commit | Merged at (UTC / WIB) | Scope | Post-merge CI on `main` |
|---|---|---|---|---|
| [#49 — TRIAD-0 Blueprint v1.0](https://github.com/DharuWitjaksono/zero-os/pull/49) | `70a6cf41974ac8f749f836da9941832f1c867ab9` | 29 Dec 2026 23:45:11 UTC / 30 Dec 2026 06:45:11 WIB | Adds the three-layer engineering-assurance blueprint. | #371 — PASS, run [52639479113](https://github.com/DharuWitjaksono/zero-os/actions/runs/52639479113). |
| [#50 — static-mut budget and raw-identifier correction](https://github.com/DharuWitjaksono/zero-os/pull/50) | `cc0840a6b303468f5b498fe3366f860b29fd2c7b` | 29 Dec 2026 23:58:36 UTC / 30 Dec 2026 06:58:36 WIB | Adds `[static_mut_budget]` enforcement and excludes raw identifiers such as `r#unsafe` from the unsafe-token count. | #373 — PASS, 7/7, run [52641476500](https://github.com/DharuWitjaksono/zero-os/actions/runs/52641476500). |
| [#51 — TRIAD-0 and repository administration reconciliation](https://github.com/DharuWitjaksono/zero-os/pull/51) | `6f99b6d346a91f744e955bc7637190a74f6071dc` | 30 Dec 2026 15:27:08 UTC / 30 Dec 2026 22:27:08 WIB | Registers TRIAD-0 and reconciles documentation, phase tracking, and repository administration. | #376 — PASS, 7/7, push run [52780688267](https://github.com/DharuWitjaksono/zero-os/actions/runs/52780688267). |
| [#52 — TRIAD documentation corrections](https://github.com/DharuWitjaksono/zero-os/pull/52) | `3dbfaa5ee277c482bbd11ec91841a625d10c32c9` | 30 Dec 2026 19:34:22 UTC / 31 Dec 2026 02:34:22 WIB | Corrects the maintained TRIAD documentation's edition, sources, and language; closes DOC11 and DOC12. | #378 — PASS, 7/7, push run [52824621793](https://github.com/DharuWitjaksono/zero-os/actions/runs/52824621793). |

CI attribution is commit- and event-specific. Runs #376 and #378 are post-merge push workflows on `main`. Their seven successful jobs prove only the checks that actually ran on their respective commits.

### CI #378 evidence boundary

- The `cargo-deny` action log shows the exact command `check licenses sources --all-features`. It did not run the `advisories` check.
- DOC4 remains open in the deferred-work ledger for a future cargo-deny advisory-check run.
- No Kani or Verus job/step ran in this workflow.
- A 7/7 workflow result does not establish formal verification or complete any TRIAD-0 phase by itself.

## 3. TRIAD-0 documentation and phase status

| Item | Observed status | Evidence boundary |
|---|---|---|
| TRIAD-0 documentation baseline | MERGED | PRs #49, #51, and #52 update and reconcile maintained documentation. |
| Phase 0 — workspace unsafe-budget gate | DONE | The gate covers all 26 workspace members; PRs #47/#48 established the gate and coverage. |
| Phase 1 — static-mut budget and raw-identifier handling | PARTIALLY COMPLETE | PR #50 implements the budget gate and raw-identifier exclusion. TRIAD-1 remains open for the outstanding `[require_forbid]` configuration/comment review. |
| Phase 2 — budget-0 crate attribute readiness | NOT STARTED / NOT VERIFIED | Seven budget-0 crates still have `require_forbid = false` in the current `docs/unsafe_budget.toml`. No crate-by-crate closure or `#![forbid(unsafe_code)]` readiness claim is made. |
| Phase 3 — proptest/goblin differential oracle | DEFERRED | Dependency graph, lockfile, and cargo-deny result remain unverified. |
| Phase 4 — Kani/Verus formal verification | DEFERRED | CI #378 did not run Kani or Verus; isolated workflow and measured runner cost remain future work. |

The evidence labels are not interchangeable: **IMPLEMENTED != BUILT != TESTED != VALIDATED**. Each status must remain scoped to its recorded evidence.

## 4. Stage 8 status boundary

| Substage | Status | Evidence boundary |
|---|---|---|
| 8a — PE32+ parser and kernel self-test | VALIDATED | Read-only parser and kernel self-test; no general Windows runtime. |
| 8b-1 — strict layout validator | HOST-TESTED | Host unit-test coverage; does not independently prove loader execution. |
| 8b-2 — pure no_std mapping plan | HOST-TESTED | Host unit-test coverage; no independent PMM/VMM runtime proof. |
| 8b-3 — test-only kernel loader | VALIDATED (functional QEMU scope) | Repository-pinned synthetic fixture and test harness only; not a general PE loader or full SMEP/SMAP validation. |
| 8c-1 — compiler-produced PE32+ and imports | PARTIALLY IMPLEMENTED / HOST-TESTED | Fixture, directory policy, relocations, and import/IAT library routines have host tests. No kernel integration, Stage 8c-1 QEMU execution, minimal NTDLL, or Console I/O validation. |
| 8c-2 — GPU 3D and audio | LOCKED / NOT STARTED | Blocked behind completion and acceptance of 8c-1. |

The existing RG-01 QEMU matrix is not a Stage 8c-1 end-to-end test. HOST-TESTED does not prove QEMU, Ring 3, or bare-metal behavior.

## 5. Governance and source-of-truth

- [Standard PR Merge SOP v1.3](PR_MERGE_SOP_v1.3.md) is mandatory for PR #40 onward.
- [Repository Administration SOP](REPO_ADMINISTRATION.md) governs CI attribution, snapshot lifecycle, and branch housekeeping.
- [TRIAD-0 Blueprint v1.0](TRIAD-0_BLUEPRINT_v1.0.md) is the assurance roadmap; it does not override architecture or subsystem specifications.
- [Global Deferred-Work Ledger](../todo/DEFERRED_WORK.md) is the normative register for open [DEFER] work.
- The Master Blueprint must not contain volatile PR heads, branch inventories, or workflow run IDs.

## 6. Interpretation limits

- This is a dated checkpoint, not a live dashboard.
- The current main SHA, PR #51/#52 merge metadata, open-PR count, retained historical branch, and post-merge CI #376/#378 were re-queried for this snapshot.
- The commit count is intentionally not asserted because the inspected GitHub metadata did not expose a verified main-history total.
- Ruleset settings, open-issue count, and complete remote branch inventory were not re-queried.
- A green workflow applies only to the exact commit, event, and checks executed.
- CI #378 ran cargo-deny license/source checks only; it did not run advisory checks, Kani, or Verus.
- No Phase 2 crate-level `forbid(unsafe_code)` readiness claim is made.
- No cargo-deny PASS claim is made for advisory checks.
- Preserve `docs/reconcile-audit-stage-0-6`; no branch deletion is authorized by this snapshot.
