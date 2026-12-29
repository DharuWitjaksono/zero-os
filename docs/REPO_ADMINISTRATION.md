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

Branch lifecycle rules are stable; branch names, heads, and repository setting values are volatile and belong only in the dated [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md).

- Never delete or force-push `main`.
- Keep active PR branches until the PR is merged or formally closed.
- Synchronize a branch with the latest `main` before merge. The default local procedure is `git fetch origin` followed by `git rebase origin/main`; do not assume GitHub's Update Branch control is enabled.
- After merge, verify the merge commit and its successful post-merge CI before deleting the source branch.
- Do not delete a branch based only on its name or age. Match it to the merged PR and retain its merge/CI evidence first.
- Preserve `docs/reconcile-audit-stage-0-6` until the maintainer explicitly decides its disposition.
- Automatic branch deletion may be disabled. Check the current repository setting in the snapshot; perform verified manual cleanup when automatic deletion is unavailable.
- After remote branch cleanup, contributors should run `git fetch --prune` locally.

Do not put a dated branch inventory, individual branch SHA, or current PR count in this procedure.

## 7. Ruleset and review policy

Before each merge, inspect the current GitHub ruleset and compare its required status checks with the workflow definition on the target branch.

- Confirm the ruleset targets the default branch and is actively enforced.
- Read the exact required status-check contexts and whether strict branch-up-to-date checks are enabled.
- Confirm current review, conversation-resolution, deletion, and non-fast-forward requirements.
- Do not assume a configured review count, branch-update action, or auto-delete setting from a previous snapshot.
- Treat GitHub's current ruleset and repository settings as authoritative for the live operation; record observations in the dated snapshot only.

The project review process may impose an explicit maintainer review even when GitHub does not enforce an approval count.

## 8. Documentation and release hygiene

- Maintained documentation must use professional US English.
- The Master Blueprint is the canonical architecture and stage summary. Subsystem specs remain authoritative for their detailed contracts.
- The dated snapshot is the only place for volatile GitHub operational details.
- Historical plans must be clearly marked as superseded.
- Every visual asset must be accurately labeled as a design mockup, monitor photograph, or direct runtime capture.
- Do not claim reproducible PDF generation until the repository contains the pinned renderer, scripts, filters, and build command.

## 9. Operational checkpoint

The [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md) is the sole repository document for dated operational observations, including main SHA, merged/open PRs, CI runs, branch inventory, ruleset ID, and repository-setting values. Query GitHub directly before a live merge, release, or branch-cleanup decision.
