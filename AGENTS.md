# Repository Engineering Rules

These rules apply to automated agents and human contributors working in this repository.

## Build and verification

- **Offload first:** Run builds, tests, Clippy, cargo-deny, and QEMU/OVMF verification through GitHub Actions on ubuntu-24.04. Do not start blind, heavyweight local builds unless the task explicitly requires them.
- **Windows shell:** Use PowerShell 5.1. Do not use &&, ternary expressions, or empty catch blocks. Set ErrorActionPreference to Stop. Prefer UseBasicParsing and LiteralPath. Write UTF-8 without a BOM.
- **Fail closed:** Never mask a failing check with an always-successful shell expression, lint suppression used to hide a defect, or a weakened assertion. Do not stage the entire working tree blindly.
- Before committing, inspect git status --short and git diff --stat. Run scripts/anti-cheat-check.sh staged without bypassing hooks.

## Rust and kernel safety

- Keep the core 100% Rust and no_std where specified.
- Keep every unsafe block minimal and document its invariant with a SAFETY comment.
- Never create aliased shared or mutable references over MMIO or DMA memory.
- Add regression or negative tests for logic and boundary fixes.
- Do not move AHCI, NVMe, or VirtIO-net DMA ownership into Ring 3 before Stage 9 IOMMU validation.

## Clean-room and project boundaries

- Do not copy, port, adapt, or launder GPL/LGPL or proprietary implementation code into the MIT core.
- External projects may be used as references for public architecture concepts and observable behavior only, subject to their licenses.
- LiberNT is a black-box behavioral reference only.
- Keep ZERO OS kernel/system architecture separate from AURORA OS, WinRust, and Horizon Launcher.
- DESIGN.md is the current AURORA v0.6 visual authority. Do not revive the superseded v1.3 palette as the active design system.

## Documentation and scope discipline

- All maintained documentation must use professional US English.
- Use IMPLEMENTED, BUILT, TESTED, and VALIDATED as distinct evidence levels. Every claim must identify its scope and evidence boundary.
- Keep volatile commit, PR, branch, and CI data in the dated repository snapshot, not in the canonical architecture blueprint.
- Mark historical documents as superseded and link to the current source of truth.
- Change only files required by the approved task. Do not add unrelated refactors or speculative status claims.


## Mandatory PR merge governance

- Read and follow [Standard PR Merge SOP v1.3](docs/PR_MERGE_SOP_v1.3.md) for every PR from #40 onward. It is the normative source for review evidence, audit limits, PR size, risk handling, merge gates, and post-merge sequencing.
- Never label a finding BLOCKER / HIGH unless all five required fields are present: exact location, concrete failure mechanism, reproducer or explicit violated contract, active-gate impact, and permanent fix with a regression test.
- Do not block on speculation, future-stage scenarios, or unrelated refactoring. Track non-fatal work in [todo/DEFERRED_WORK.md](todo/DEFERRED_WORK.md) using `ID | closure stage | file or issue number`; do not create parallel cross-stage ledgers.
- Limit substantive audits to two rounds. Re-audit only the corrective diff and regressions caused by it; do not reopen unchanged code without new evidence.
- Keep PRs atomic: one subsystem and approximately 100–400 changed lines by default. Split work spanning more than two subsystems unless a documented hotfix or inseparable cross-crate ABI/trait exception applies.
- Do not squash-merge until all six SOP gates pass on the exact PR head against the latest `main`: clean scope; no valid open BLOCKER / HIGH; all required CI green with no skipped targets; precise negative tests; truthful HOST-TESTED / VALIDATED / NOT VALIDATED status; and traceable [DEFER] entries.
- After merge, verify one successful post-merge CI run on `main` before creating the next branch. If it fails, revert the responsible merge commit first and deliver the correction in a separate PR.
