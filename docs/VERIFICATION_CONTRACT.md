# ZERO OS Verification Contract

This contract defines the evidence required to make implementation and validation claims across ZERO OS core modules. It applies from Stage 2 onward and is intended to prevent host-only tests or unrelated green CI runs from being presented as runtime proof.

## 1. Evidence levels

| Level | Required evidence | Permitted claim |
|---|---|---|
| IMPLEMENTED | Source or configuration is present in the reviewed branch. | The feature is implemented in source. |
| BUILT | The relevant target compiles successfully. | The target builds. |
| TESTED | The relevant automated or manual tests pass. | The named tests pass. |
| HOST-TESTED | Host-side tests pass. | Host behavior is tested; kernel runtime is not implied. |
| VALIDATED | The named end-to-end/runtime acceptance scenario passes with reproducible evidence. | Only the stated scenario is validated. |

These levels are not interchangeable. A component may be implemented but not built, or host-tested but not validated in QEMU. State the exact scope and evidence for every claim.

## 2. Contract requirements for core code

Every new function or change in high-risk core crates, including elf64, pmm, vmm, hipc, cap, and kernel subsystems, must:

- Document preconditions and postconditions. Unsafe functions must include a precise Safety contract.
- Use Result with explicit error types or actively enforce the relevant invariant.
- Use checked arithmetic for address, offset, size, alignment, and range calculations.
- Fail closed on invalid input instead of silently clamping, wrapping, or substituting a default.
- Include positive and negative host unit tests for relevant contract boundaries.

## 3. Runtime verification requirements

Host unit tests and Clippy alone do not validate a kernel subsystem. For every subsystem whose acceptance criteria require kernel execution:

- Run the relevant on-CPU smoke test or self-test during boot.
- Emit stable serial markers for the acceptance path.
- Assert those markers in scripts/qemu-boot-test.sh or an equivalent CI test.
- Use QEMU + OVMF 4 MB for the configured profiles.
- Record the exact CPU and memory profile used.
- Preserve the expected isa-debug-exit code or equivalent completion signal.

A Stage 8b-3 loader claim additionally requires the repository-pinned synthetic fixture, Ring 3 execution/exit evidence, NXE validation, and the deterministic failed-load rollback matrix described in the Stage 8b specification.

## 4. CI attribution

CI evidence must match the exact commit under discussion:

1. Match workflow head_sha to the exact PR head or main commit.
2. Record the workflow event: pull_request or push.
3. Inspect all required check names and conclusions.
4. For post-merge claims, verify a push workflow on the exact merge commit.
5. Do not reuse CI IDs from older heads or different events.

A green CI run proves only that its checks passed. It does not automatically establish semantic correctness, clean-room compliance, complete security hardening, or a runtime path that the workflow did not exercise.

## 5. TODO and stage-tracker check-off policy

A tracker item may be marked complete only when:

- The relevant code or document is present on main.
- Required tests pass on the relevant commit.
- CI checks required by the repository ruleset pass on that same head.
- Runtime evidence exists when the acceptance criterion requires runtime behavior.
- Deferred scope and untested hardware scenarios are still documented.

Do not mark an entire stage complete because one subcomponent passed. Keep partial status and remaining gates visible.

## 6. Current required CI contexts

The protected main branch currently requires:

- rust-checks
- rg01-qemu-matrix (1, 1024M)
- rg01-qemu-matrix (1, 2048M)
- rg01-qemu-matrix (2, 1024M)
- rg01-qemu-matrix (2, 2048M)
- rg01-qemu-matrix (4, 1024M)
- rg01-qemu-matrix (4, 2048M)

Consult the [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md) for the dated observation of repository ruleset settings.
