## Summary

<!-- What changed and why? -->

## Scope

- [ ] One subsystem; no unrelated changes.
- [ ] The changed-file scope matches the stated task.

**Included**
- 

**Out of scope**
- 

## Implementation and verification status

- Status: [ ] IMPLEMENTED  [ ] BUILT  [ ] HOST-TESTED  [ ] VALIDATED  [ ] NOT VALIDATED
- Base commit:
- PR head SHA:
- Required CI run(s) for this exact head:
- Runtime/evidence boundary:
- Known limitations:

## Six merge-gate status (Standard PR Merge SOP v1.3)

- [ ] Scope is clean and appropriately sized.
- [ ] No evidence-backed BLOCKER / HIGH finding remains open.
- [ ] All required CI checks pass on this exact head; no required target is skipped.
- [ ] Negative tests assert exact errors where applicable.
- [ ] Validation labels match the evidence actually collected.
- [ ] All non-fatal work is recorded in the [global DEFER ledger](../todo/DEFERRED_WORK.md) and any PR-specific additions are listed below.
- [ ] Any parser/loader [DEFER] item that becomes reachable from an active kernel execution path is closed in this PR with regression coverage; otherwise the affected code remains disconnected and the item stays deferred.

## [DEFER] ledger

Global register: [`todo/DEFERRED_WORK.md`](../todo/DEFERRED_WORK.md). Format: `ID | closure stage | file or issue number`

- None

## Review readiness

- [ ] Branch is current with the latest `main`.
- [ ] Required review threads are resolved.
- [ ] Diff and changed-file scope have been checked.
