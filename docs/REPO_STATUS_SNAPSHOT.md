# ZERO OS Repository Status Snapshot

**Observation date:** 2 January 2027 (Asia/Jakarta, WIB)  
**Observation scope:** `main` after PRs #64 and #63 were merged and post-merge CI #409 completed. This snapshot records the named PR/CI evidence below; branch inventory and open-PR count are not re-asserted here.  
**Repository:** `DharuWitjaksono/zero-os`  
**Snapshot type:** dated GitHub checkpoint, not a live dashboard. Query GitHub again before merge, release, or branch-cleanup decisions.

## 1. Main baseline

| Item | Observed state |
|---|---|
| Default branch | `main` |
| Main SHA | `313df34a290e75309333a26013e86a48fdada92b` |
| Latest main commit | `chore(ci): enable cargo-deny advisories and dev license audit (DOC4) (#63)` |
| Commit count | NOT RE-VERIFIED — the checks in this refresh establish the branch head but do not establish the total main-history count. |
| Visibility / license | Public repository; MIT license file is present. |
| Open pull requests | 0 at observation, after PR #61 merged. |
| Remote branches observed | `main` and `docs/reconcile-audit-stage-0-6` only; merged PR #60/#61 source branches are absent from the current branch listing. |
| Retained historical branch | `docs/reconcile-audit-stage-0-6` — confirmed present; preserve it and do not delete. |
| Latest verified post-merge workflow | CI #409 — PASS, 7/7 (0 failed, 0 pending), push workflow on `main` at `313df34a290e75309333a26013e86a48fdada92b`; run [53279265704](https://github.com/DharuWitjaksono/zero-os/actions/runs/53279265704). |

The #409 push workflow head SHA matches the `main` checkpoint recorded above. Its seven successful jobs are `rust-checks` and the six RG-01 QEMU matrix targets (1, 2, and 4 CPUs at 1024M and 2048M).

### Repository settings and ruleset observed

- Repository setting `delete_branch_on_merge`: `true`; squash merging is enabled.
- Active ruleset: `protect-main` (ID `30558850`), targeting the default branch.
- Required status checks are strict and contain exactly: `rust-checks`, `rg01-qemu-matrix (1, 1024M)`, `rg01-qemu-matrix (1, 2048M)`, `rg01-qemu-matrix (2, 1024M)`, `rg01-qemu-matrix (2, 2048M)`, `rg01-qemu-matrix (4, 1024M)`, and `rg01-qemu-matrix (4, 2048M)`.
- The ruleset also requires pull requests and prohibits branch deletion and non-fast-forward updates. Its required approval count is `0`; code-owner approval and review-thread resolution are not required by this ruleset. There are no bypass actors.
- The branch API reports `main` as protected. The parked historical branch remains unprotected.

This is an observation of the current ruleset and repository settings, not a claim that every desired governance control is enabled. The ruleset configuration is authoritative for the live merge operation.

## 2. Recent merged changes and exact CI evidence

| PR | Merge commit | Merged at (UTC / WIB) | Scope | Post-merge CI on `main` |
|---|---|---|---|---|
| [#49 — TRIAD-0 Blueprint v1.0](https://github.com/DharuWitjaksono/zero-os/pull/49) | `70a6cf41974ac8f749f836da9941832f1c867ab9` | 29 Dec 2026 23:45:11 UTC / 30 Dec 2026 06:45:11 WIB | Adds the three-layer engineering-assurance blueprint. | #371 — PASS, run [52639479113](https://github.com/DharuWitjaksono/zero-os/actions/runs/52639479113). |
| [#50 — static-mut budget and raw-identifier correction](https://github.com/DharuWitjaksono/zero-os/pull/50) | `cc0840a6b303468f5b498fe3366f860b29fd2c7b` | 29 Dec 2026 23:58:36 UTC / 30 Dec 2026 06:58:36 WIB | Adds `[static_mut_budget]` enforcement and excludes raw identifiers such as `r#unsafe` from the unsafe-token count. | #373 — PASS, 7/7, run [52641476500](https://github.com/DharuWitjaksono/zero-os/actions/runs/52641476500). |
| [#51 — TRIAD-0 and repository administration reconciliation](https://github.com/DharuWitjaksono/zero-os/pull/51) | `6f99b6d346a91f744e955bc7637190a74f6071dc` | 30 Dec 2026 15:27:08 UTC / 30 Dec 2026 22:27:08 WIB | Registers TRIAD-0 and reconciles documentation, phase tracking, and repository administration. | #376 — PASS, 7/7, push run [52780688267](https://github.com/DharuWitjaksono/zero-os/actions/runs/52780688267). |
| [#52 — TRIAD documentation corrections](https://github.com/DharuWitjaksono/zero-os/pull/52) | `3dbfaa5ee277c482bbd11ec91841a625d10c32c9` | 30 Dec 2026 19:34:22 UTC / 31 Dec 2026 02:34:22 WIB | Corrects maintained TRIAD documentation's edition, sources, and language; closes DOC11 and DOC12. | #378 — PASS, 7/7, push run [52824621793](https://github.com/DharuWitjaksono/zero-os/actions/runs/52824621793). |
| [#53 — repository snapshot refresh](https://github.com/DharuWitjaksono/zero-os/pull/53) | `28abfcb73da32929f1b7348810a93b6f5dd4b370` | 31 Dec 2026 00:58:45 UTC / 31 Dec 2026 07:58:45 WIB | Refreshes the dated repository snapshot. | #380 — PASS, 7/7, push run [52874846635](https://github.com/DharuWitjaksono/zero-os/actions/runs/52874846635). |
| [#54 — TRIAD-1 require_forbid policy clarification](https://github.com/DharuWitjaksono/zero-os/pull/54) | `c59d8dd39090e8d13202173e27ea524bb1d4ddd2` | 31 Dec 2026 01:28:30 UTC / 31 Dec 2026 08:28:30 WIB | Clarifies the default `[require_forbid]` comment and closes TRIAD-1 in the deferred-work ledger. | #382 — PASS, 7/7, push run [52878842853](https://github.com/DharuWitjaksono/zero-os/actions/runs/52878842853). |
| [#55 — Rattle-inspired Pillar III documentation](https://github.com/DharuWitjaksono/zero-os/pull/55) | `f33cf620824a6251eefc42cfcfae8997041ab0ff` | 1 Jan 2027 06:23:50 UTC / 1 Jan 2027 13:23:50 WIB | Expands the Rattle/AnTT conceptual architecture and proof/evidence boundaries in the TRIAD-0 blueprint. | #384 — PASS, 7/7, push run [53100185503](https://github.com/DharuWitjaksono/zero-os/actions/runs/53100185503). |
| [#56 — TRIAD-2 budget-0 crate enforcement](https://github.com/DharuWitjaksono/zero-os/pull/56) | `8916e3fcde335e297f26ccebc8adf49837c06727` | 2 Jan 2027 00:02:00 UTC / 2 Jan 2027 07:02:00 WIB | Adds `#![forbid(unsafe_code)]` to the seven remaining budget-0 crates and enables all 15 budget-0 crates in `[require_forbid]`. | #386 — PASS, 7/7, push run [53220091067](https://github.com/DharuWitjaksono/zero-os/actions/runs/53220091067). |
| [#58 — TRIAD-3 proptest/Goblin differential oracle](https://github.com/DharuWitjaksono/zero-os/pull/58) | `9fcacfb45c542e3fd0289a916ac3c6d5ab0b67cc` | 2 Jan 2027 02:55:07 UTC / 2 Jan 2027 09:55:07 WIB | Adds pinned `proptest` / `goblin` dev-dependencies and five named parser/differential tests; all five were visibly executed and passed in PR CI #393. | #394 — PASS, 7/7, push run [53238642230](https://github.com/DharuWitjaksono/zero-os/actions/runs/53238642230). |
| [#60 — D1 DIR64 relocation overlap validation](https://github.com/DharuWitjaksono/zero-os/pull/60) | `b18f1db5b091f2f9c4af625b715ea3ea0dd54290` | 2 Jan 2027 04:57:39 UTC / 2 Jan 2027 11:57:39 WIB | Rejects duplicate and partially overlapping DIR64 fixup targets before image mutation; adds five regression tests. | PR CI #397 — PASS, 7/7, run [53249047321](https://github.com/DharuWitjaksono/zero-os/actions/runs/53249047321), 4m35s; post-merge CI #398 — PASS, 7/7, run [53251123921](https://github.com/DharuWitjaksono/zero-os/actions/runs/53251123921), 4m34s. |
| [#61 — D2 import/IAT overlap validation](https://github.com/DharuWitjaksono/zero-os/pull/61) | `c640e1ab790652582b54be3cf5b74fc3bec3bdcf` | 2 Jan 2027 08:10:11 UTC / 2 Jan 2027 15:10:11 WIB | Rejects IAT writes overlapping import metadata, ILTs, DLL/symbol names, and other IAT slots; follow-up removes repeated quadratic thunk/name rescans and adds a 10,000-import scale regression. | PR CI #399 — PASS, 7/7, run [53252993667](https://github.com/DharuWitjaksono/zero-os/actions/runs/53252993667), 4m27s (initial revision); final-head PR CI #400 — PASS, 7/7, run [53263492122](https://github.com/DharuWitjaksono/zero-os/actions/runs/53263492122), 4m45s; post-merge CI #401 — PASS, 7/7, run [53270427180](https://github.com/DharuWitjaksono/zero-os/actions/runs/53270427180), 4m33s. |
| [#64 — smoltcp / heapless dependency upgrade](https://github.com/DharuWitjaksono/zero-os/pull/64) | `d85f084669e8e1a4c92f7f52fbc0e336862edc72` | 2 Jan 2027 | Upgrades smoltcp `0.12.0` → `0.14.0` and heapless `0.8.0` → `0.9.4` for virtio-net and `Cargo.lock`. | PR CI — PASS, 7/7, run [53276110348](https://github.com/DharuWitjaksono/zero-os/actions/runs/53276110348); post-merge CI #407 — PASS, 7/7. |
| [#63 — DOC4 cargo-deny advisory and dev-license audit](https://github.com/DharuWitjaksono/zero-os/pull/63) | `313df34a290e75309333a26013e86a48fdada92b` | 2 Jan 2027 | Enables `cargo-deny check advisories licenses sources`; `deny.toml` sets `ignore = []`, `unsound = "all"`, `unmaintained = "all"`, and `include-dev = true`. | Post-merge CI #409 — PASS, 7/7, run [53279265704](https://github.com/DharuWitjaksono/zero-os/actions/runs/53279265704). |

All post-merge runs shown above are push workflows on `main` at their respective merge commits. PR CI and post-merge CI are distinct evidence.

### Latest CI #409 evidence boundary

- Event: `push`; branch: `main`; head SHA: `313df34a290e75309333a26013e86a48fdada92b`.
- Result: 7/7 successful, 0 failed, 0 pending; run [53279265704](https://github.com/DharuWitjaksono/zero-os/actions/runs/53279265704).
- Successful jobs: `rust-checks` and all six `rg01-qemu-matrix` combinations (1, 2, and 4 CPUs at 1024M and 2048M).

### D1/D2 overlap-validation closure evidence (2 January 2027)

- **D1 — PR #60:** merged as `b18f1db5b091f2f9c4af625b715ea3ea0dd54290`. PR CI #397 passed 7/7 on head `81b9cfef658d193fb803ae572959ff7865e37ff5` (4m35s); post-merge CI #398 passed 7/7 on the merge commit (4m34s). The PR added five regression tests for duplicate, partial, cross-block, adjacent, and zero-delta duplicate DIR64 targets.
- **D2 — PR #61:** merged as `c640e1ab790652582b54be3cf5b74fc3bec3bdcf`. Initial PR CI #399 passed 7/7 on head `c3ab8d85d9dc5f05872198f569c939236bc478bb` (4m27s). After the P2 quadratic-rescan finding, follow-up commit `9790cadfb12459c103c434ee05ae7d22f9a6d400` changed validation to compare contiguous descriptor ranges and added `validates_large_import_table_without_quadratic_rescan`; final-head PR CI #400 passed 7/7 (4m45s). The Graphify P2 thread is resolved/outdated. Post-merge CI #401 passed 7/7 on `main` at `c640e1a` (4m33s).
- **Scope boundary:** D1/D2 are CLOSED / VALIDATED for the stated `zero-pe` library overlap-validation contracts. These results do not establish kernel integration, general PE compatibility, or a Stage 8c-1 QEMU execution path.

### PR #58 CI #393 evidence boundary

- Event: `pull_request`; head SHA: `9d7de1dd361a668373eab9531beb82c3f2810c27`; run [53236055305](https://github.com/DharuWitjaksono/zero-os/actions/runs/53236055305).
- Result: 7/7 successful. The `rust-checks` job log visibly records all five required tests as `... ok`: `arbitrary_byte_slices_do_not_panic`, `single_byte_mutations_of_valid_fixture_do_not_panic`, `stage8b_synthetic_fixture_matches_goblin`, `stage8c_compiler_fixture_matches_goblin`, and `goblin_differential_survives_section_payload_mutations`. Their test binaries report `0 ignored`.
- The same job ran `cargo-deny` with `check licenses sources`, which passed. The workflow did not run the `advisories` check; no advisory-scan result is claimed.

### CI #378 evidence boundary

- The earlier CI #378 run used `check licenses sources --all-features` and did not run advisory checks. DOC4 was subsequently closed by PR #63: the workflow now runs `cargo-deny check advisories licenses sources`, with post-merge CI #409 passing 7/7 on `313df34`.
- No Kani or Verus job/step ran in this workflow.
- A 7/7 workflow result does not establish formal verification or complete a TRIAD-0 phase by itself.

## 3. TRIAD-0 documentation and phase status

| Item | Observed status | Evidence boundary |
|---|---|---|
| TRIAD-0 documentation baseline | MERGED | PRs #49, #51, #52, #55, and #58 maintain and reconcile the assurance blueprint; PR #58 closes the Phase 3 host-side differential-oracle implementation. |
| Phase 0 — workspace unsafe-budget gate | DONE | PRs #47/#48 established the gate; the PR #56 record reports the check covering 26/26 workspace members. Rerun after workspace membership or counting-rule changes. |
| Phase 1 — static-mut budget and policy reconciliation | DONE | PR #50 implements the budget gate and raw-identifier exclusion; PR #54 clarifies the `[require_forbid]` default/comment policy and closes TRIAD-1. |
| Phase 2 — budget-0 crate attribute enforcement | DONE | PR #56 adds the attribute to the seven remaining eligible crates and enables all 15/15 budget-0 crates in `[require_forbid]`. The PR record reports 26/26 workspace members checked and 50/50 targeted crate tests passed. |
| Phase 3 — proptest/goblin differential oracle | DONE / VALIDATED | PR #58 locks `proptest 1.12.0` and `goblin 0.10.7` as test-only dev-dependencies; all five required tests passed visibly in PR CI #393 with `0 ignored`; `cargo-deny check licenses sources` passed; post-merge CI #394 passed 7/7 on `9fcacfb`. D1 and D2 are separately CLOSED / VALIDATED for `zero-pe` overlap-validation scope by PRs #60/#61; kernel integration is not claimed. |
| Phase 4 — Kani/Verus formal verification | DEFERRED | No Kani/Verus proof result is claimed. The isolated workflow and measured runner cost remain future work; see D4. |
| Phase 5 — optional hardening | OPTIONAL | Incremental removal of historical `static mut` declarations and supply-chain improvements remain optional follow-on work. |

The PR #56 result does not mean the kernel contains no `unsafe`: its recorded `zero-kernel` baseline remains 155 `unsafe` occurrences and 18 `static mut` declarations. The budget-0 crate prohibition is a scoped policy result, not a whole-kernel unsafe-removal claim.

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

The existing RG-01 QEMU matrix is not a Stage 8c-1 end-to-end test. HOST-TESTED does not prove QEMU, Ring 3, or bare-metal behavior. D1 (PR #60) and D2 (PR #61) close the library-level DIR64-target and IAT-write overlap-validation items only; neither merge establishes kernel integration or Stage 8c-1 runtime validation.

## 5. Governance and source-of-truth

- [Standard PR Merge SOP v1.3](PR_MERGE_SOP_v1.3.md) is mandatory for PR #40 onward.
- [Repository Administration SOP](REPO_ADMINISTRATION.md) governs CI attribution, snapshot lifecycle, and branch housekeeping.
- [TRIAD-0 Blueprint v1.0](TRIAD-0_BLUEPRINT_v1.0.md) is the assurance roadmap; it does not override architecture or subsystem specifications.
- [Global Deferred-Work Ledger](../todo/DEFERRED_WORK.md) is the normative register for open [DEFER] work.
- The Master Blueprint must not contain volatile PR heads, branch inventories, or workflow run IDs.

## 6. Interpretation limits

- This is a dated checkpoint, not a live dashboard.
- Main SHA, zero-open-PR count, the two-branch inventory, ruleset ID/settings, repository merge settings, PR #53–#64 metadata, and the latest post-merge CI were re-queried for this snapshot.
- The main-history commit count and open-issue count were not independently re-verified and are intentionally not asserted.
- The retained branch `docs/reconcile-audit-stage-0-6` must be preserved. This refresh does not re-assert the remote branch inventory or open-PR count.
- Ruleset observations are point-in-time settings; re-query before every merge.
- A green workflow applies only to its exact commit, event, and checks executed.
- CI #393 for PR #58 ran cargo-deny license/source checks only; it did not run advisory checks. No Kani or Verus proof result is claimed.
- Phase 2 closes the budget-0 crate-attribute rollout. Phase 3 is separately DONE / VALIDATED by PR #58's host-side parser/differential tests; D1/D2 are CLOSED / VALIDATED at the `zero-pe` library overlap-validation layer by PRs #60/#61; Phase 4 / D4 remains DEFERRED.
- No cargo-deny PASS claim is made for advisory checks.
- No Kani or Verus proof result is claimed.
