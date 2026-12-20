# ZERO OS Verification Contract

This contract locks down three mandatory engineering gates for all core **ZERO OS** modules (Stage 2 onward) without breaking previously validated code.

## Gate 1 — Explicit `requires` / `ensures` / `error` Contracts
Every new function or change in high-risk core crates (`crates/elf64`, `crates/pmm`, `crates/vmm`, `crates/hipc`, `crates/cap`, and subsequent kernel subsystems) must:
- Explicitly document preconditions (`# Safety` where `unsafe`) and postconditions.
- Return `Result<_, ErrorEnum>` or actively enforce invariants (alignment, bounds, already-mapped, double-free) instead of assuming happy paths.
- Ship both positive and negative host unit tests covering contract boundaries.

## Gate 2 — Mandatory QEMU + OVMF 4MB Runtime Self-Tests
Host unit tests and `clippy` alone do not ship a subsystem. Every new core subsystem must:
- Run an on-CPU smoke/self-test during boot (e.g., `PMM:`, `VMM: cr3=`).
- Add serial marker assertions to `scripts/qemu-boot-test.sh` so CI fails fast on runtime regressions.

## Gate 3 — Single Merge Gate for `todo/` Check-Offs
Items in `todo/` move to `[x]` only after all checks are **green** on the same commit:
1. `cargo fmt --all -- --check`
2. `cargo test --locked --workspace --exclude uefi-loader --exclude zero-kernel`
3. `cargo clippy --locked ... -- -D warnings` (host, `x86_64-unknown-uefi`, and `x86_64-unknown-none`)
4. Full `rg01-qemu-matrix` (`-smp 1/2/4` × `1024M/2048M` on `ubuntu-24.04` + OVMF 4MB)
