# ZERO OS Repository Status Snapshot

**Observation date:** 30 December 2026 (UTC)  
**Repository:** `DharuWitjaksono/zero-os`  
**Snapshot type:** dated GitHub checkpoint, not a live dashboard. Query GitHub again before merge, release, or branch-cleanup decisions.

## 1. Main baseline

| Item | Observed state |
|---|---|
| Default branch | `main` |
| Main SHA | `cc0840a6b303468f5b498fe3366f860b29fd2c7b` |
| Visibility / license | Public / MIT (previously observed; re-check for legal decisions) |
| Last verified post-merge workflow | CI #373 — PASS, 7/7, push workflow on `main` at `cc0840a` |

This checkpoint supersedes the 29 December 2026 main-SHA and recent-PR observations in the earlier snapshot. Repository ruleset settings, open issues/PRs, and remote branch inventory were not re-queried for this checkpoint and are intentionally not asserted here.

## 2. Recent merged changes and exact CI evidence

| PR | Merge commit | Scope | PR CI | Post-merge CI |
|---|---|---|---|---|
| [#49 — TRIAD-0 Blueprint v1.0](https://github.com/DharuWitjaksono/zero-os/pull/49) | `70a6cf41974ac8f749f836da9941832f1c867ab9` | Adds the three-layer engineering-assurance blueprint. | #370 — PASS, run [52637401735](https://github.com/DharuWitjaksono/zero-os/actions/runs/52637401735). | #371 — PASS, run [52639479113](https://github.com/DharuWitjaksono/zero-os/actions/runs/52639479113). |
| [#50 — static_mut budget and raw-identifier correction](https://github.com/DharuWitjaksono/zero-os/pull/50) | `cc0840a6b303468f5b498fe3366f860b29fd2c7b` | Adds `[static_mut_budget]` enforcement and excludes raw identifiers such as `r#unsafe` from the unsafe-token count. | #372 — PASS, run [52640647252](https://github.com/DharuWitjaksono/zero-os/actions/runs/52640647252). | #373 — PASS, 7/7, run [52641476500](https://github.com/DharuWitjaksono/zero-os/actions/runs/52641476500). |

CI attribution is commit- and event-specific. The post-merge runs above are push workflows on `main`; they prove only the configured checks that ran. They do not prove completion of TRIAD-0 phases, formal verification, or Stage 8c-1 kernel integration.

## 3. TRIAD-0 documentation and phase status

| Item | Observed status | Evidence boundary |
|---|---|---|
| TRIAD-0 Blueprint v1.0 | MERGED | Added by PR #49. |
| Phase 0 — workspace unsafe-budget gate | DONE | PRs #47/#48; 26/26 workspace members covered. |
| Phase 1 — static-mut budget and raw-identifier handling | PARTIALLY COMPLETE | PR #50 implements the budget gate and raw-identifier exclusion. Remaining `[require_forbid]` review is tracked in the TRIAD-0 blueprint and deferred-work ledger. |
| Phase 2 — seven budget-0 crate attributes | NOT STARTED / NOT VERIFIED | Requires a dedicated crate-by-crate review; no claim is made here that all seven crates are ready for `#![forbid(unsafe_code)]`. |
| Phase 3 — proptest/goblin differential oracle | DEFERRED | D3; dependency graph, lockfile, and cargo-deny result remain to be verified in the implementation PR. |
| Phase 4 — Kani/Verus formal verification | DEFERRED | D4; isolated workflow and measured runner cost remain future work. |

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
- Ruleset settings, open PR/issue counts, and remote branch inventory were not re-queried on 30 December 2026.
- A green workflow applies only to the exact commit, event, and checks executed.
- No Phase 2 crate-level `forbid(unsafe_code)` readiness claim is made.
- No cargo-deny PASS claim is made for the proposed proptest/goblin dependency graph until the actual locked graph is checked.
- Preserve `docs/reconcile-audit-stage-0-6`; no branch deletion is authorized by this snapshot.
