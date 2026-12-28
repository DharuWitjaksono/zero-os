## Summary

<!-- Describe the change and the user-visible or engineering outcome. -->

## Change classification

- [ ] Kernel / systems implementation
- [ ] Test coverage
- [ ] Documentation only
- [ ] CI / repository administration
- [ ] Design reference only

## Scope

**Included**
- 

**Explicitly out of scope**
- 

## Evidence and verification

- Base branch and SHA:
- PR head SHA:
- Relevant CI run URL(s):
- Required check result:
- Runtime scope, if applicable:
- Known limitations:

## Contract and risk review

- [ ] Checked arithmetic and explicit error handling are used where applicable.
- [ ] Positive and negative regression tests cover changed behavior.
- [ ] Unsafe / MMIO / DMA invariants are documented where applicable.
- [ ] Clean-room and license boundaries are preserved.
- [ ] No unrelated files or speculative refactors are included.
- [ ] Documentation reflects IMPLEMENTED / BUILT / TESTED / VALIDATED accurately.
- [ ] No protected workflow or build configuration was changed without explicit scope approval.

## Review readiness

- [ ] The branch is based on the latest main or its synchronization is documented.
- [ ] Required CI checks pass on this exact PR head.
- [ ] Review comments and threads are resolved.
- [ ] The diff and changed-file scope have been checked.
- [ ] The PR is ready for maintainer review.


## Standard PR Merge SOP v1.3 — mandatory for PR #40 onward

**Audit rounds completed:** 0 / 1 / 2  
**[DEFER] ledger (ID | closure stage | file or issue):**
- None / 

### Six merge gates

- [ ] **Scope:** The diff is clean and limited to the relevant subsystem; the ~100–400-line default or a documented exception is respected.
- [ ] **Findings:** No valid BLOCKER / HIGH remains open. Each such finding includes exact location, mechanism, evidence/reproducer, active-gate impact, and permanent fix with regression coverage.
- [ ] **CI:** Required checks pass on this exact PR head against the latest `main`; no required QEMU matrix target is skipped and the CI result is not attributed from another SHA.
- [ ] **Negative tests:** Failure paths assert the exact error with `assert_eq!` where applicable; a bare `.is_err()` is not sufficient.
- [ ] **Status accuracy:** HOST-TESTED, VALIDATED, and NOT VALIDATED are used accurately and only for the evidence scope actually exercised.
- [ ] **Deferred work:** Every non-fatal or future-stage item is traceable in the `[DEFER]` ledger and is not used to hold an otherwise complete PR.

### Audit and post-merge controls

- [ ] No more than two substantive audit rounds were used; re-audit was limited to the corrective diff and regressions it triggered.
- [ ] The branch is current with the latest `main`, and all review threads are resolved.
- [ ] After merge, one successful post-merge CI run on `main` will be verified before the next branch is created.
