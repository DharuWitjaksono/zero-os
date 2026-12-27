# ZERO OS Repository Status Snapshot

**Observation date:** 27 December 2026  
**Repository:** `DharuWitjaksono/zero-os`  
**Snapshot type:** dated GitHub checkpoint, not a live dashboard. Re-query GitHub before merge or release decisions.

## Main baseline at observation

| Item | Observed state |
|---|---|
| `main` | `9c474e4` — squash merge of PR #33 (`fix(elf64,serial): harden ELF64 entry/version checks and fix MCR comment`). |
| Main protection | Active repository ruleset `protect-main` (ID `30558850`), targeting the default branch. |
| Required CI | Seven contexts: `rust-checks` and six `rg01-qemu-matrix` combinations (1/2/4 CPUs × 1024M/2048M). |
| Branch lifecycle settings | `delete_branch_on_merge=false`; `allow_update_branch=false`. Merged branches persist until deleted explicitly, and open PR branches are not automatically updated from base. |
| Review requirement | `required_approving_review_count = 0`; the ruleset enforces CI but does not require an approval review. |
| Post-merge CI for PR #29 | Run #222 / `52126693075`, `push` on `f162e42c78a262c610da2678322977bab354eebd`: `SUCCESS`. |
| Post-merge CI for PR #34 | Run #219 / `52120047980`, `push` on `b49abcd0dfe599ae3c612d2e30b927ac4bb37b68`: `SUCCESS`. |
| Post-merge CI for PR #32 | Run #215 / `52116003476`, `push` on `e1de7c7e7a0fdde2ee589de25fdd854ab3d31ac2`: `SUCCESS` 7/7. |
| Post-merge CI for PR #33 | Triggered on `9c474e4` at merge time; verify completion on GitHub Actions before release decisions. |

## Recently merged PRs

| PR | State | Merge commit | Scope / evidence |
|---|---|---|---|
| [#27 — Master Blueprint v2.4](https://github.com/DharuWitjaksono/zero-os/pull/27) | `MERGED` | `812791ba154bb47222ae92c849bd95c959a4d2cd` | Consolidated Master Blueprint and repository snapshot. |
| [#28 — Stage 8b-1 strict layout validator](https://github.com/DharuWitjaksono/zero-os/pull/28) | `MERGED` | `36065bf15400e0cdf4114b570ed6c96f755b21de` | `HOST-TESTED`; 20/20 `zero-pe` host tests reported passing. No PE-loader QEMU/Ring 3 proof. Post-merge CI #203 7/7. |
| [#29 — Stage 8b-2 mapping plan](https://github.com/DharuWitjaksono/zero-os/pull/29) | `MERGED` | `f162e42c78a262c610da2678322977bab354eebd` | `HOST-TESTED`; pure `no_std` 4 KiB mapping plan with F-01 fix (`43b4a3a`). Post-merge CI #222 (`52126693075`) `SUCCESS`. No PE-loader QEMU/Ring 3 proof. |
| [#30 — Stage 1–7 README/tracker maintenance](https://github.com/DharuWitjaksono/zero-os/pull/30) | `MERGED` | `5e3c49eb2ba309a0e38476dbf189994b413729f1` | Documentation and visual evidence index. Post-merge CI #207 7/7. |
| [#31 — Master Blueprint/status sync](https://github.com/DharuWitjaksono/zero-os/pull/31) | `MERGED` | `031ec340ea1a4cca80f384c6dfb11227b61e03b0` | Documentation-only. PR CI #208 7/7; post-merge CI #210 7/7. |
| [#32 — Stage 8b section-layout clarifications](https://github.com/DharuWitjaksono/zero-os/pull/32) | `MERGED` | `e1de7c7e7a0fdde2ee589de25fdd854ab3d31ac2` | Docs-only: PE headers remain unmapped; raw-data alignment/offset rules; empty sections skipped; zero-`VirtualSize` with raw data rejected. PR CI #211 7/7; post-merge CI #215 (`52116003476`) `SUCCESS` 7/7. |
| [#33 — ELF64 and serial hardening](https://github.com/DharuWitjaksono/zero-os/pull/33) | `MERGED` | `9c474e4` | ELF64 `EI_VERSION`, `usize::try_from`, `e_entry` within `p_filesz`, regression tests, and `serial.rs` MCR comment fix. Pre-merge PR run #223 (`52136190166`) on `5c8bce8` passed 7/7 `SUCCESS`. |
| [#34 — Repo admin status & lifecycle reconciliation](https://github.com/DharuWitjaksono/zero-os/pull/34) | `MERGED` | `b49abcd0dfe599ae3c612d2e30b927ac4bb37b68` | Docs-only administrative reconciliation. Post-merge CI #219 (`52120047980`) `SUCCESS`. |

## Open PRs at observation

None prior to this documentation synchronization PR (`docs/blueprint-roadmap-sync`).

## Stage 8 status

| Substage | Status | Evidence boundary |
|---|---|---|
| 8a — PE32+ parser and kernel self-test | `VALIDATED` | Existing parser and kernel self-test evidence; does not imply a PE loader. |
| 8b-1 — strict layout validator | `HOST-TESTED` | PR #28 merged; 20/20 host unit tests reported passing. No PE-loader QEMU/Ring 3 proof. |
| 8b-2 — pure mapping plan | `HOST-TESTED` | PR #29 merged (`f162e42`); F-01 fix included. No PE-loader QEMU/Ring 3 proof. |
| 8b-3 — PMM/VMM integration and Ring 3 | `NOT STARTED` | No loader integration or PE-loader Ring 3 runtime evidence. |
| 8c-1 — compiler-produced PE / imports / relocations / minimal `NTDLL` | `LOCKED` | Not started; prerequisite before GPU/audio (`8c-2`). |
| 8c-2 — GPU 3D + audio | `LOCKED` | Not started. |

## Branch housekeeping

All previously merged source branches (including PR #23, #24, #25, #29, #30, #31, #32, #33, and #34 branches) have been removed from `origin`.

Only `origin/main` and `origin/docs/reconcile-audit-stage-0-6` (preserved for PR #1, closed without merge, until an explicit archive/delete decision) remain on `origin` outside active PR branches.

## PDF reproducibility

`[DEFER]` — `docs/build/`, tracked render scripts, Lua filters, and a pinned Pandoc version have not been found in the repository tree. Do not claim reproducible PDF output until those build inputs and commands are committed.

## Interpretation limits

- A green CI run only proves the exact workflow checks on its `head_sha`; it does not close code-review findings or prove runtime paths not exercised by that workflow.
- `HOST-TESTED` is not PE-loader QEMU, Ring 3, or bare-metal validation.
- This file is a dated checkpoint. The live GitHub PR and Actions pages supersede it for current operational decisions.
- See [Repository Administration SOP](REPO_ADMINISTRATION.md) for rules that prevent stale snapshots, incorrect CI attribution, premature merge, and orphaned branches.
