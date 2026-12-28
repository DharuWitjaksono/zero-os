# Repository Administration and Status Lifecycle

**Purpose:** prevent stale status claims, incorrect CI attribution, orphaned branches, and merges that bypass the project review gate.

## 1. Source-of-truth hierarchy

Use the following order of authority:

1. **Merged main source and commit history** define the active implementation and contracts.
2. **Subsystem specifications and stage trackers** define technical requirements and acceptance criteria.
3. **The Master Blueprint** provides the stable, consolidated architecture and stage summary.
4. **Merged pull requests and matching workflow/runtime evidence** substantiate changes and validation claims.
5. **The Standard PR Merge SOP v1.3** is the mandatory review and merge policy for PR #40 onward. It governs evidence quality, audit limits, PR scope, merge gates, and post-merge sequencing.
6. **The Repository Status Snapshot** records a dated GitHub observation; it is not a live dashboard.
7. **Open pull requests** are proposals, not implemented repository state.

For live operational decisions, query GitHub directly and verify the exact branch, commit, checks, reviews, and merge state.

## 2. CI attribution gate

A CI result may be attributed to a PR or commit only when all relevant fields match:

- The workflow run head SHA exactly matches the PR head or commit being discussed.
- The triggering event is recorded. A pull_request run and a push run are not interchangeable.
- All required checks are reviewed by name, not only the aggregate conclusion.
- A post-merge claim uses a push workflow on the exact merge commit on main.
- A passing workflow proves only the checks that ran. It does not prove semantic correctness, audit completion, or runtime behavior that was not exercised.

Never reuse an old run number for a new PR head.

## 3. Mandatory PR review and merge policy

The [Standard PR Merge SOP v1.3](PR_MERGE_SOP_v1.3.md) is the normative and mandatory policy for every PR from #40 onward. It supersedes informal reviewer preferences where they conflict with its evidence, audit, scope, and merge-gate requirements.

Operational requirements:

1. **Establish the exact review target.** Record PR state, base branch, exact head SHA, changed-file list, diff statistics, required checks for that SHA, review state, unresolved threads, and synchronization with the latest `main`.
2. **Apply the complete evidence burden.** A BLOCKER / HIGH finding is valid only when it has an exact location, a concrete technical mechanism, a reproducer or explicit violated contract, an active-gate impact, and a permanent fix with a regression test. Unsupported or future-stage concerns are **[DEFER]**.
3. **Stop after two substantive audit rounds.** Re-audit only the corrective diff and regressions it triggers. Do not reopen unchanged code without new evidence.
4. **Keep PRs atomic.** From PR #40 onward, the default is one subsystem and approximately 100–400 changed lines. Split unrelated or over-broad work, subject only to the documented hotfix and inseparable cross-crate ABI/trait exceptions.
5. **Pass all six merge gates.** The six gates in the SOP are mandatory: clean/in-scope diff; no valid open BLOCKER / HIGH; green CI without skipped required targets; precise negative tests; truthful validation status; and traceable **[DEFER]** entries.
6. **Use the required defer ledger.** Record non-fatal or future-stage work in the exact format `ID | closure stage | file or issue number`. Do not use it to hold an otherwise complete PR.
7. **Squash-merge only after the gates pass.** A `mergeable=true` response is not a review result. CI for another SHA is not valid evidence for the current head.

After merge, record the merge commit and verify one successful post-merge push workflow on `main` before creating the next branch. If that workflow fails, revert the responsible merge commit first and deliver the correction in a separate PR. PR CI is not post-merge CI.

## 4. Status vocabulary

Use these labels consistently:

- **IMPLEMENTED:** source code or configuration is present in the repository.
- **BUILT:** the relevant target compiles successfully.
- **TESTED:** the relevant automated or manual test passed.
- **HOST-TESTED:** host-side tests passed; no kernel runtime claim is implied.
- **VALIDATED:** the named end-to-end or runtime acceptance scenario passed, with evidence.
- **SPECIFIED:** a documented design or contract exists, but implementation may not.
- **PLANNED:** approved future work not yet implemented.
- **DEFERRED:** intentionally postponed behind a named gate or dependency.
- **NOT TESTED / UNKNOWN:** evidence is absent or insufficient.

A stage can contain several statuses at once. Do not promote a subcomponent's status to the whole stage.

## 5. Snapshot lifecycle

A repository snapshot is a **dated checkpoint**, not a live status file.

Each snapshot should include:

- Observation date and timezone.
- Main SHA at observation.
- Open/merged PR and issue state, where relevant.
- PR head SHA, workflow run ID, event, and result for important recent changes.
- Repository settings and ruleset observations.
- Branch housekeeping observations.
- Explicit interpretation limits.

Refresh the snapshot at meaningful milestones, such as a stage closeout, repository audit, or release preparation. Do not update it on every push or individual CI job transition. The snapshot's own commit cannot truthfully contain its future final main SHA; avoid self-referential churn.

The Master Blueprint should not contain volatile PR head SHAs, branch state, or workflow run IDs.

## 6. Branch lifecycle and repository settings

At the 28 December 2026 observation, before documentation PR #39 was opened at 04:55 UTC:

- The repository setting delete_branch_on_merge is false. Merged source branches therefore remain until explicitly deleted.
- allow_update_branch is false. GitHub does not provide the automatic update-branch action under this setting.
- The active protect-main ruleset targets the default branch, blocks deletion and non-fast-forward updates, and requires seven status checks.
- required_approving_review_count is 0. CI is enforced, but GitHub does not enforce a reviewer approval count.

Branch policy:

- Never delete or force-push main.
- Keep active PR branches until the PR is merged or formally closed.
- After merge, verify the merge commit and post-merge CI before deleting the source branch.
- Preserve docs/reconcile-audit-stage-0-6 until the maintainer explicitly decides its disposition.
- Do not delete a branch based only on its name or age. Match it to its PR and merge status first.
- After remote branch cleanup, contributors should run git fetch --prune locally.

The three source branches for merged PRs #36, #37, and #38 were still present at the 28 December checkpoint. The available GitHub connection used for this audit supports branch and ruleset reads but does not expose a remote branch-delete operation. Do not infer that those branches were deleted.

## 7. Ruleset and review policy

The active protect-main ruleset requires:

- rust-checks
- rg01-qemu-matrix (1, 1024M)
- rg01-qemu-matrix (1, 2048M)
- rg01-qemu-matrix (2, 1024M)
- rg01-qemu-matrix (2, 2048M)
- rg01-qemu-matrix (4, 1024M)
- rg01-qemu-matrix (4, 2048M)

The ruleset uses strict status checks and blocks branch deletion and non-fast-forward updates on the protected default branch. It currently requires zero approval reviews. The project review process may still require explicit maintainer approval before merge; do not assume GitHub enforces that requirement.

Repository-level settings must be changed through an authorized GitHub administration action. This workflow does not silently change review requirements, auto-delete settings, or branch-update settings.

## 8. Documentation and release hygiene

- Maintained documentation must use professional US English.
- The Master Blueprint is the canonical architecture and stage summary. Subsystem specs remain authoritative for their detailed contracts.
- The dated snapshot is the only place for volatile GitHub operational details.
- Historical plans must be clearly marked as superseded.
- Every visual asset must be accurately labeled as a design mockup, monitor photograph, or direct runtime capture.
- Do not claim reproducible PDF generation until the repository contains the pinned renderer, scripts, filters, and build command.

## 9. Repository checkpoint

At the 28 December 2026 checkpoint, the public MIT repository had no open pull requests and no open issues. The branch and workflow details are recorded in [REPO_STATUS_SNAPSHOT.md](REPO_STATUS_SNAPSHOT.md).
