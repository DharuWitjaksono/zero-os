# Standard PR Merge SOP — ZERO OS

**Version:** 1.3  
**Document class:** Engineering governance / mandatory merge policy  
**Status:** Current normative policy  
**Effective scope:** Pull requests #40 and later. This policy became effective after PRs #37, #38, and #39 had merged into `main`; it is not retroactive and does not require those historical PRs to be split.

This document is the English-language canonical repository version of *SOP Standar Merge PR: ZERO OS v1.3*. It defines the evidence standard, audit limits, PR sizing rules, risk handling, and merge gates for human and AI-assisted reviews.

## 1. Core merge principle

The merge standard is not “zero imperfections forever.” A PR is mergeable when it is free of fatal defects in the active execution path, supported by real execution evidence, and limited to its approved scope.

Once all six merge gates in Section 6 pass, close the audit and squash-merge. Reviewers and AI agents must not hold a PR for hypothetical scenarios, speculative future requirements, or unrelated refactoring.

## 2. Evidence burden: no speculation, no unsupported claims

A reviewer or AI agent must not block a merge or assign **BLOCKER** / **HIGH** severity unless all three evidence requirements below are satisfied:

1. **Exact location.** Identify the exact `file:line`, symbol, or verbatim log excerpt that was actually inspected. Do not cite code that has not been opened or logs that have not been read.
2. **Concrete failure mechanism.** Explain how the failure occurs. For ABI, paging, MMIO/DMA, numeric, or hardware-sensitive behavior, include the relevant bit, mask, shift, offset, or memory-ordering detail.
3. **Reproducer or explicit contract violation.** Provide the command, test, or input that triggers the failure, or quote the explicit violated requirement—for example, an Intel/AMD Software Developer's Manual (SDM), UEFI specification, an `unsafe` / `// SAFETY:` invariant, or a `#[repr(C)]` contract.

Claims such as “this might fail later,” “this looks risky,” “what if a future stage does this,” or “this should be refactored while we are here” do not qualify as blockers. Record them as **[DEFER]** instead.

### 2.1 Exception: attacker-controlled input

Attacker-controlled input—such as PE, ELF, or FAT files, or IPC messages—is not a hypothetical scenario.

A parser defect demonstrated with a concrete input may be recorded as **[DEFER]** while the affected module is not connected to an active execution path. It must be fixed in the PR that connects that module to the active path.

### 2.2 Required format for every BLOCKER / HIGH finding

Every BLOCKER / HIGH finding must contain all five fields:

| Field | Required content |
|---|---|
| **Location** | Exact `path/to/file.rs:line`, symbol, or CI job/log identifier. |
| **Mechanism** | Concrete technical failure, including bit/flag/ordering details where relevant. |
| **Evidence / reproducer** | Error output, failing test, triggering input/command, or the exact violated primary specification/contract. |
| **Active-gate impact** | Why this PR must be held now, in the currently active path or merge gate. |
| **Permanent fix** | The minimal, targeted correction plus a regression test. |

If any field is missing, or is supported only by a prediction, the claim is invalid as a merge blocker.

## 3. Audit stop rules

- **Re-audit only the corrective diff.** After a finding is fixed, the next review checks the newly changed lines and confirms that the original blocker is closed. Do not reopen unchanged code unless the correction provides evidence of a triggered regression.
- **Maximum of two substantive audit rounds.** The process consists of the initial audit and one focused re-audit. If the second round finds no new BLOCKER / HIGH issue that satisfies the complete evidence format in Section 2.2, close the audit.
- **Separate existing debt and future-stage work.** Issues that predate the PR or belong to a later phase must be tracked in the relevant todo/snapshot or issue tracker. They must not be used to hold an otherwise complete PR.
- **Use the required one-line [DEFER] format:**

  `ID | closure stage | file or issue number`

  Examples:

  | ID | Closure stage | File |
  |---|---|---|
  | D1 | Before Stage 8c-2 installs relocations into the kernel | `crates/zero-pe/src/reloc.rs` |
  | D2 | Before Stage 8c-2 installs imports into the kernel | `crates/zero-pe/src/import.rs` |

## 4. PR sizing and atomicity

- **Default:** one PR should change one subsystem, with an ideal size of approximately **100–400 changed lines**, excluding documentation and automatically generated snapshot files.
- **Split when necessary:** a PR that changes more than two subsystems, or whose diff expands beyond directly related work, must be split into separate PRs.
- **Valid exceptions:** emergency hotfixes and cross-crate ABI/trait changes that cannot be separated without breaking the build.
- **Effective date:** this sizing rule applies from PR #40 onward, after PRs #37, #38, and #39 merged into `main`. It is not retroactive to those merged PRs.

## 5. Risk detection and BLOCK vs. [DEFER] matrix

| Risk category | Required detection / evidence | BLOCK vs. [DEFER] |
|---|---|---|
| **Bugs, logic errors, and edge cases** | Unit and boundary tests for `0`, maximum, maximum + 1, unaligned, partial/truncated, and page-crossing inputs. Assert the exact error with `assert_eq!`; a bare `.is_err()` is insufficient. | Block when the defect affects an active path. Future-stage edge cases are **[DEFER]**. |
| **Security and buffer overflow** | Use `checked_*` arithmetic, validate bounds before slicing/indexing, fail closed on invalid input, and audit `unsafe` code with a clear `// SAFETY:` invariant. | Block out-of-bounds access, integer overflow, or `unsafe` code without a clear invariant. |
| **Memory leaks and corruption** | Use RAII / rollback guards and OOM fault-injection tests (for example, `map_4k_with_rollback`). Verify that `free_frame` does not release reserved frames or shared kernel sub-tables in a shallow-cloned PML4. Zero user frames to prevent information disclosure. | Block kernel/loader corruption or frame leaks. |
| **Deadlocks, races, and concurrency** | Run QEMU with SMP (2 or more CPUs). Preserve lock ordering: do not hold a spinlock with interrupts disabled while waiting for an IPI/TLB shootdown; do not acquire the shootdown lock in the target IPI handler. Apply `fence(Release)` followed by `fence(SeqCst)` before the doorbell, and keep `swapgs` transitions symmetric. | Block a demonstrated hang or data race in an active path. |
| **Infinite loops and timeouts** | Use a measured hardware counter (PIT/TSC with `wrapping_sub` and a fallback when TSC is not invariant), enforce a hard retry limit, and use `hlt` in idle/halt loops to prevent QEMU host CPU spin. | Block faults in active hardware protocols or polling loops. |
| **Regressions** | Run existing tests in debug and release with `cargo test --locked`; pass every configured QEMU boot-matrix target without skips; pass `sh scripts/anti-cheat-check.sh ci`. Preserve the relevant commit boundary for `git bisect`. | Block when a previously passing test/boot target fails or is skipped. |
| **Bottlenecks and inefficient algorithms** | Inspect hot-path complexity; avoid O(n²) work and heap allocation in IRQ/IPC paths. | Block only when the issue disables a gate or creates a concrete denial-of-service condition. Micro-optimizations are **[DEFER]**. |
| **Dependency and configuration failures** | Keep `Cargo.lock` locked and use `--locked`; follow the pinned `rust-toolchain.toml`; run format, Clippy with `-D warnings`, and license/SPDX checks through `cargo-deny`. | Block broken builds/CI or GPL/LGPL dependencies entering the MIT core without a clean-room basis. |
| **Merge conflicts and branch desynchronization** | Check `git diff --stat origin/main...HEAD` for unrelated commits/files and verify required checks against the latest `main`. | Block until the branch is synchronized and the diff is clean; synchronize locally by rebasing onto the latest main. Use GitHub's Update branch control only when repository settings enable it. |
| **Feature creep and PR size** | Keep one subsystem per PR and approximately 100–400 changed lines by default. Split work spanning more than two unrelated subsystems unless a valid exception applies. | Do not hold a focused bug fix for future refactoring. Split or record unrelated work as **[DEFER]**. This rule applies from PR #40 onward. |
| **Missing or stale documentation** | Update the contract/specification directly affected by the change, including ABI, bit offsets, and HOST-TESTED vs. VALIDATED status. | Wording nitpicks and typos are **[DEFER]**. |

## 6. Six mandatory squash-merge gates

After all six gates pass, close the audit and squash-merge.

1. **Clean, small, in-scope diff.** `git diff --stat origin/main...HEAD` must show only relevant files and no unrelated commits. From PR #40 onward, target one subsystem and approximately 100–400 changed lines unless a documented ABI or hotfix exception applies.
2. **No valid open BLOCKER / HIGH findings.** This applies to active-path defects in unsafe code, paging/bit-level ABI, memory safety, SMP/locking, security/buffer overflow, regressions, and active-path misconfiguration. Every finding must satisfy all five fields in Section 2.2.
3. **Green CI with no false-green results.** Formatting, Clippy with `-D warnings`, `cargo test --locked` (debug and release for critical crates), every configured QEMU boot-matrix target, and `sh scripts/anti-cheat-check.sh ci` must pass against the latest `main`. No required target may be skipped.
4. **Sharp negative tests.** Failure-path tests must use `assert_eq!` on the exact error, not merely `.is_err()`.
5. **Truthful validation status.** Distinguish **HOST-TESTED**, **VALIDATED**, and **NOT VALIDATED**. A physical device that has not been tested is not a failed test.
6. **Traceable non-fatal work.** Record every remaining non-fatal item as `ID | closure stage | file or issue number` under **[DEFER]**. Do not use it to block merge.

## 7. Post-merge operating rule

After a PR is merged into `main`, wait for one successful post-merge CI run on `main` before creating the next branch.

If `main` CI fails after a merge, revert the commit responsible for the failure first. Deliver the correction in a separate PR.

## 8. Configuration and evidence boundaries

Do not hard-code volatile values in this SOP, including the Rust toolchain version, QEMU matrix size, or branch-protection rule names. Verify the current configuration directly in `rust-toolchain.toml`, the GitHub Actions workflow, and repository rulesets.

A passing CI run proves only the checks that actually ran on the exact commit. Keep HOST-TESTED, QEMU-validated, Ring 3, and bare-metal claims distinct and tied to their evidence.

---

**Governance owner:** ZERO OS maintainers  
**Canonical reference:** This file is the mandatory PR review and merge policy for PR #40 and later.
