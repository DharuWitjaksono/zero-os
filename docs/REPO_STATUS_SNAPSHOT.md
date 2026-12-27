# ZERO OS Repository Status Snapshot

**Observation date:** 27 December 2026  
**Repository:** `DharuWitjaksono/zero-os`  
**Snapshot type:** dated GitHub checkpoint, not a live dashboard. Re-query GitHub before merge or release decisions.

## Main baseline at observation

| Item | Observed state |
|---|---|
| `main` | `e1de7c7e7a0fdde2ee589de25fdd854ab3d31ac2` — squash merge of PR #32 (Stage 8b specification clarifications). |
| Main protection | Active repository ruleset `protect-main` (ID `30558850`), targeting the default branch. |
| Required CI | Seven contexts: `rust-checks` and six `rg01-qemu-matrix` combinations (1/2/4 CPUs × 1024M/2048M). |
| Branch lifecycle settings | `delete_branch_on_merge=false`; `allow_update_branch=false`. These settings explain why merged branches persist and open PR branches are not automatically updated from base. |
| Review requirement | `required_approving_review_count = 0`; the ruleset enforces CI but does not require an approval review. |
| Current post-merge CI | Run #215 / `52116003476`, `push` on the exact `main` SHA above: `IN_PROGRESS` at last observation (`rust-checks` still running; QEMU matrix jobs had not started). |
| Previous completed main CI | Run #210 / `52105584945`, `SUCCESS` 7/7 on the prior main commit `031ec340ea1a4cca80f384c6dfb11227b61e03b0`. This is not the post-merge result for PR #32. |

## Recently merged PRs

| PR | State | Merge commit | Scope / evidence |
|---|---|---|---|
| [#27 — Master Blueprint v2.4](https://github.com/DharuWitjaksono/zero-os/pull/27) | `MERGED` | `812791ba154bb47222ae92c849bd95c959a4d2cd` | Consolidated Master Blueprint and repository snapshot. |
| [#28 — Stage 8b-1 strict layout validator](https://github.com/DharuWitjaksono/zero-os/pull/28) | `MERGED` | `36065bf15400e0cdf4114b570ed6c96f755b21de` | `HOST-TESTED`; 20/20 `zero-pe` host tests reported passing. No PE-loader QEMU/Ring 3 proof. Post-merge CI #203 7/7. |
| [#30 — Stage 1–7 README/tracker maintenance](https://github.com/DharuWitjaksono/zero-os/pull/30) | `MERGED` | `5e3c49eb2ba309a0e38476dbf189994b413729f1` | Documentation and visual evidence index. Post-merge CI #207 7/7. |
| [#31 — Master Blueprint/status sync](https://github.com/DharuWitjaksono/zero-os/pull/31) | `MERGED` | `031ec340ea1a4cca80f384c6dfb11227b61e03b0` | Documentation-only. PR CI #208 7/7; post-merge CI #210 7/7. |
| [#32 — Stage 8b section-layout clarifications](https://github.com/DharuWitjaksono/zero-os/pull/32) | `MERGED` | `e1de7c7e7a0fdde2ee589de25fdd854ab3d31ac2` | Docs-only: PE headers remain unmapped; raw-data alignment/offset rules; empty sections skipped; zero-`VirtualSize` with raw data rejected. PR CI #211 7/7. Post-merge CI #215 was still running at observation. |

## Open PRs at observation

| PR | State | Branch head | Exact-head CI | Branch relation to observed `main` |
|---|---|---|---|---|
| [#29 — Stage 8b-2 mapping plan](https://github.com/DharuWitjaksono/zero-os/pull/29) | `OPEN / REVIEW REQUIRED`; do not merge on CI alone. | `feat/stage-08b-2-mapping-plan` @ `2509e2c5ad360e403e7b4ec28772b2f34b1af7f0`. Commit `43b4a3a` (F-01 correction) is in the branch history. | PR run #213 / `52112968197`: `SUCCESS` 7/7 on this exact head. | 4 commits ahead / 1 behind; merge base `031ec340ea1a4cca80f384c6dfb11227b61e03b0`. Needs sync/re-check after PR #32 merge. |
| [#33 — ELF64 and serial hardening](https://github.com/DharuWitjaksono/zero-os/pull/33) | `OPEN / REVIEW REQUIRED`; code review not performed in this administrative pass. | `fix/elf64-serial-hardening` @ `874374d6e24fb12a0de0f11004f64021432ee960`. | PR run #214 / `52112971187`: `SUCCESS` 7/7 on this exact head. Earlier run #212 failed on previous head `77be3ee`; #214 is the succeeding newer-head run. | 2 commits ahead / 1 behind; merge base `031ec340ea1a4cca80f384c6dfb11227b61e03b0`. Needs sync/re-check after PR #32 merge. |

## Stage 8 status

| Substage | Status | Evidence boundary |
|---|---|---|
| 8a — PE32+ parser and kernel self-test | `VALIDATED` | Existing parser and kernel self-test evidence; does not imply a PE loader. |
| 8b-1 — strict layout validator | `HOST-TESTED` | PR #28 merged; 20/20 host unit tests reported passing. No PE-loader QEMU/Ring 3 proof. |
| 8b-2 — pure mapping plan | `OPEN / REVIEW REQUIRED` | PR #29 contains an F-01 correction commit and CI #213 passes on the observed head. Substantive review and current-main sync remain before merge. |
| 8b-3 — PMM/VMM integration and Ring 3 | `NOT STARTED` | No loader integration or PE-loader Ring 3 runtime evidence. |
| 8c | `LOCKED` | Not started. |

## Branch housekeeping

Merged source branches still present at observation; all are safe **candidates** for deletion after confirming the associated PR remains merged:

- `docs/readme-stage-1-7-maintenance` — PR #30
- `docs/stage-08a-closeout` — PR #25
- `docs/stage-08b-spec-clarifications` — PR #32
- `docs/stage-8b-status-sync-20261227` — PR #31
- `feat/stage-08-pe-test` — PR #24
- `feat/stage-08-zero-pe` — PR #23

Preserve `docs/reconcile-audit-stage-0-6` for PR #1 (closed without merge) until an explicit archive/delete decision. Keep the open PR #29 and #33 branches.

## PDF reproducibility

`[DEFER]` — `docs/build/`, tracked render scripts, Lua filters, and a pinned Pandoc version have not been found in the repository tree. Do not claim reproducible PDF output until those build inputs and commands are committed.

## Interpretation limits

- A green CI run only proves the exact workflow checks on its `head_sha`; it does not close code-review findings or prove runtime paths not exercised by that workflow.
- `HOST-TESTED` is not PE-loader QEMU, Ring 3, or bare-metal validation.
- An F-01 fix commit being present is not equivalent to an accepted review.
- This file is a dated checkpoint. The live GitHub PR and Actions pages supersede it for current operational decisions.
- See [Repository Administration SOP](REPO_ADMINISTRATION.md) for rules that prevent stale snapshots, incorrect CI attribution, premature merge, and orphaned branches.
