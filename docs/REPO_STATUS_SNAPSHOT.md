# ZERO OS Repository Status Snapshot

**Snapshot date:** 27 December 2026 — live GitHub state checked after PR #30 merge  
**Repository:** `DharuWitjaksono/zero-os`  
**Purpose:** volatile GitHub state only. This file is not an architecture specification and does not establish implementation or runtime validation beyond the cited records.

> Refresh this file from GitHub whenever the main commit, an open PR head, or a workflow run changes. Always compare the run's `head_sha` with the PR head before associating a CI result with that PR revision.

## Main baseline

| Item | Verified state at snapshot |
|---|---|
| `main` | `5e3c49eb2ba309a0e38476dbf189994b413729f1` (merge commit for PR #30: Stage 1–7 README and tracker maintenance). |
| Main CI | Run #207 / `52077351513`, push event on the exact `main` SHA above; `completed / SUCCESS`, 7/7 jobs. Includes `rust-checks` and all six RG-01 QEMU matrix jobs. |

## Recently merged PRs

| PR | State | Merge commit | Head / scope | CI evidence |
|---|---|---|---|---|
| [#27 - Master Blueprint v2.4](https://github.com/DharuWitjaksono/zero-os/pull/27) | `MERGED` | `812791ba154bb47222ae92c849bd95c959a4d2cd` | Consolidated master blueprint v2.4 and associated documentation. | Merged into `main`; see live PR/workflow history for its branch-specific CI. |
| [#28 - Stage 8b-1 strict PE32+ layout validator](https://github.com/DharuWitjaksono/zero-os/pull/28) | `MERGED` | `36065bf15400e0cdf4114b570ed6c96f755b21de` | Strict Stage 8b-1 layout validator in `zero-pe`. `HOST-TESTED`; 20/20 `zero-pe` unit tests reported passing. No PE-loader QEMU/Ring 3 runtime proof is claimed. | Post-merge CI #203 / `52073558022`, push event on the merge commit, `SUCCESS` (7/7 jobs). |
| [#30 - Stage 1–7 README and tracker maintenance](https://github.com/DharuWitjaksono/zero-os/pull/30) | `MERGED` | `5e3c49eb2ba309a0e38476dbf189994b413729f1` | Documentation maintenance and Stage 1–7 visual evidence index. | Post-merge CI #207 / `52077351513`, push event on the exact current main commit, `SUCCESS` (7/7 jobs). |

## Open implementation pull request

| PR | State | Branch head | Files | CI for exact head |
|---|---|---|---|---|
| [#29 - Stage 8b-2 pure 4 KiB mapping plan](https://github.com/DharuWitjaksono/zero-os/pull/29) | `OPEN / HOLD MERGE` — F-01 must be fixed before merge. | `feat/stage-08b-2-mapping-plan` @ `474aa6aaf948c865eb0a5ffccb096e3eddf9ca36`. | `crates/zero-pe` mapping-plan implementation; see live PR for full file list and diff. | PR run #204 / `52074302119`, `SUCCESS` (7/7) on this exact head. Green CI does not resolve the F-01 finding or authorize merge. |

## Stage 8 status

| Substage | Status | Evidence / boundary |
|---|---|---|
| 8a — PE32+ parser and kernel self-test | `VALIDATED` | Parser and kernel runtime self-test evidence is recorded in the Master Blueprint and Stage 8a closeout. |
| 8b-1 — strict layout validator | `HOST-TESTED` | PR #28 merged. 20/20 `zero-pe` host unit tests reported passing; post-merge CI #203 7/7 SUCCESS. This is not a PE-loader QEMU or Ring 3 execution proof. |
| 8b-2 — pure mapping plan | `OPEN / HOLD MERGE` | PR #29 open. F-01 section-size/copy-range inconsistency must be corrected and regression-tested before merge. |
| 8b-3 — PMM/VMM integration and Ring 3 execution | `NOT STARTED` | No loader integration, transactional rollback runtime proof, or Ring 3 execution evidence is claimed. |

## Interpretation limits

- PR #28 establishes Stage 8b-1 host-test coverage only. CI #203 validates the repository workflow and its RG-01 matrix; it does **not** establish PE-loader QEMU execution, mapping correctness at runtime, or Ring 3 execution.
- PR #29 remains `OPEN / HOLD MERGE` because of F-01, despite its exact-head CI #204 being green. Do not merge until the finding is fixed and the requested regression verification passes.
- PR #30 is merged; run #207 is the post-merge main CI on the exact current main commit and completed 7/7 SUCCESS.
- PR #27 is already merged. The Master Blueprint v2.4 is no longer pending PR #27.
- Main commit and PR head hashes are snapshot identifiers, not permanent architecture decisions.
- Branch protection was not independently re-checked through the available repository endpoint in this review; retain it as `REPORTED`, not `VERIFIED`.

## PDF reproducibility

`[DEFER]` — `docs/build/` is absent from the repository tree. Repository search also found no tracked PDF render script, Lua filter, or pinned Pandoc version. The Markdown remains the source document, but PDF output is not yet claimed to be reproducible. Close this item only after the render scripts, filters, pinned Pandoc version, and reproducible build command are committed.

## Post-merge maintenance

Refresh this snapshot after every main merge and post-merge workflow. Verify the workflow's `head_sha` matches the current main commit before recording its result. Keep PR status separate from runtime validation: a green CI run does not automatically close a functional finding or authorize a merge.
