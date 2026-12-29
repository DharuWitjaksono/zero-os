# Contributing to ZERO OS

Thank you for considering a contribution. ZERO OS is an experimental, clean-room, 100% Rust microkernel project. Contributions must preserve its architecture, license boundaries, and evidence-based engineering process.

## 1. Before making a change

1. Read the [Master Blueprint](docs/MASTER_BLUEPRINT_v2.5.md), [Repository Administration SOP](docs/REPO_ADMINISTRATION.md), [Standard PR Merge SOP v1.3](docs/PR_MERGE_SOP_v1.3.md), and [Verification Contract](docs/VERIFICATION_CONTRACT.md). The PR Merge SOP is mandatory for PR #40 onward.
2. Check the current main branch, open pull requests, and CI state. The repository status snapshot is dated and may be stale.
3. Confirm that the proposed change belongs in ZERO OS rather than the separate AURORA OS, WinRust, or Horizon Launcher tracks.
4. Keep the change narrowly scoped. Split unrelated work into separate pull requests.

## 2. Branch and pull request workflow

- Create a descriptive branch from the latest main.
- Use prefixes such as feat/, fix/, docs/, or chore/.
- Do not commit directly to main or force-push it.
- Open a pull request against main and complete the repository PR template.
- State exactly what changed, why it changed, and what was intentionally left out.
- Include the exact head SHA and the CI run associated with that SHA. Distinguish pull_request checks from post-merge push checks.
- Resolve review comments and update the branch from main when required. Re-run CI after any code or workflow change.
- Do not merge solely because GitHub reports mergeable=true or because an unrelated CI run is green.

### Local pre-push checks

Install the repository-managed hook once in each local clone:

```sh
git config --local core.hooksPath .githooks
```

The `.githooks/pre-push` hook runs `scripts/pre-push-checks.sh` before every push. It checks `cargo fmt` and the same seven Clippy invocations used by the Rust-check CI job. Keep the hook enabled. It does not replace the required tests, cargo-deny checks, or QEMU matrix in GitHub Actions.

## 3. Review and merge discipline

The [Standard PR Merge SOP v1.3](docs/PR_MERGE_SOP_v1.3.md) is mandatory for PR #40 onward. Contributors and reviewers must follow its complete evidence format, risk matrix, six merge gates, and post-merge rule.

- Limit substantive review to two rounds: the initial review and one focused re-audit of the corrective diff plus regressions triggered by the correction.
- Re-audit only changed lines and triggered regressions. Do not reopen unchanged code without new evidence.
- A BLOCKER / HIGH finding must include all five required fields: exact location; concrete failure mechanism; reproducer or explicit violated contract; impact on an active gate; and a permanent fix with a regression test.
- Keep PRs atomic: one subsystem and approximately 100–400 changed lines by default. Split unrelated work; apply only the documented hotfix and inseparable cross-crate ABI/trait exceptions.
- Record non-fatal or future-stage items as **[DEFER]** using `ID | closure stage | file or issue number`. Speculative claims are not merge blockers.
- Merge only after all six SOP gates pass on the exact PR head against the latest `main`, review threads are resolved, and the project maintainer has explicitly approved merge where required.
- After merge, verify one successful post-merge push workflow on `main` before creating the next branch. If it fails, revert the responsible commit first and deliver a correction in a separate PR.

## 4. Rust and kernel requirements

- Preserve no_std constraints and crate boundaries.
- Keep unsafe code minimal, documented, and justified by a concrete safety invariant.
- Use checked arithmetic for address, length, alignment, and range calculations.
- Prefer explicit error types and fail-closed behavior over silent fallback.
- Add positive and negative tests for contract boundaries.
- Never use a passing host test as evidence of QEMU, Ring 3, or bare-metal behavior.
- Keep DMA-capable drivers in Ring 0 until the Stage 9 IOMMU gate is implemented and validated.

## 5. Clean-room policy

Use public specifications, independently written tests, architectural descriptions, and observable external behavior. Do not copy, port, adapt, or translate source code from proprietary, GPL, or LGPL projects into the MIT core. Do not use AI to launder restricted implementation code. Document the source and license of any external reference or asset.

## 6. Documentation requirements

- Write maintained documentation in professional US English.
- Prefer concise headings, descriptive tables, stable relative links, and explicit status definitions.
- Separate current facts from historical records and future targets.
- Label design-only statements as proposed or planned.
- Keep exact commit SHAs, PR numbers, branch heads, and CI run IDs in the dated snapshot.
- Never describe a feature as validated unless the required evidence exists for the exact scope.
- Do not claim that a referenced image, PDF, or build artifact exists unless it is present in the repository.

## 7. Verification checklist

Run the checks relevant to the change. CI currently requires:

- rust-checks
- rg01-qemu-matrix (1, 1024M)
- rg01-qemu-matrix (1, 2048M)
- rg01-qemu-matrix (2, 1024M)
- rg01-qemu-matrix (2, 2048M)
- rg01-qemu-matrix (4, 1024M)
- rg01-qemu-matrix (4, 2048M)

A documentation-only change must not alter code, build configuration, or CI workflow unless that scope is explicitly approved and independently justified.
