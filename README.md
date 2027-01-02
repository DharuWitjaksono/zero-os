# ZERO OS

[![RG-01 Boot & CI](https://github.com/DharuWitjaksono/zero-os/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/DharuWitjaksono/zero-os/actions/workflows/ci.yml)

**ZERO OS** is an experimental, clean-room, 100% Rust microkernel operating system. The initial target is x86-64. The kernel and systems architecture are deliberately separated from the AURORA OS, WinRust, and Horizon Launcher UI tracks.

## Project status

The status below reflects the merged implementation state as of 2 January 2027. Every validation label is limited to the exact test scope listed. It does not imply production readiness or completion of the full long-term stage.

| Stage | Delivered scope | Current status |
|---|---|---|
| **1 — UEFI boot / RG-01** | UEFI boot, ELF64 validation, BootInfo v3 handoff, serial markers, and positive/negative QEMU boot tests. | **VALIDATED** — QEMU + OVMF 4 MB; see [RG-01](docs/research-gates/RG-01.md). |
| **2 — Memory and scheduling** | PMM/VMM foundations, x86-64 paging, CR3, page permissions, GDT/TSS/IDT, timer, scheduler, and SMP foundations. | **VALIDATED** — within the recorded Ring 0/QEMU CI scope. |
| **3 — IPC and capabilities** | Object-handle-rights model, HIPC in TLS zone 0x100, and the minimal Service Manager. | **VALIDATED** — within the recorded Ring 0/QEMU self-test scope. |
| **4 — Storage and filesystem** | ACPI parsing, shared memory, PCIe ECAM, AHCI DMA, and read-only filesystem lookup in QEMU. | **VALIDATED (read-only)** — disk writes, power-loss safety, full AML, and AHCI hardening remain deferred. |
| **5 — Networking and drivers** | VirtIO-net, ARP/ICMP, DHCPv4, and TCP handshake/echo through smoltcp. | **VALIDATED (Ring 0 / QEMU)** — bare-metal NIC, DNS/TLS, and DMA isolation are not validated. |
| **6 — Display, shell, and OOBE** | Bare-metal minimal and desktop-live boot, four-step OOBE, PS/2 input, desktop entry, and workspace switching. | **VALIDATED (limited scope)** — physical touch, screen-reader integration, hotplug, and physical DPI remain untested. |
| **7 — ABI and native apps** | Versioned zero-abi, Service Manager lifecycle, Rights/SHM/syscall contract, and four native apps. | **VALIDATED (7a–7d; 4/4 apps)** — zero-filer remains an in-memory read-only fixture. |
| **8a — Console PE32+ parser** | Read-only PE32+ parser and kernel self-test. | **VALIDATED** — parser and QEMU self-test scope only; no general Windows runtime. |
| **8b-1 — Strict PE layout validation** | Separate strict validator with bounds, alignment, overlap, data-directory, and permission checks. | **HOST-TESTED** — host unit-test scope. |
| **8b-2 — PE mapping plan** | Pure no_std 4 KiB mapping plan with source ranges, zero-fill ranges, and page permissions. | **HOST-TESTED** — host unit-test scope. |
| **8b-3 — Test-only PE loader** | Kernel-owned loader for one hash-locked synthetic fixture, transactional failed-load rollback, and Ring 3 exit test. | **VALIDATED (functional QEMU scope)** — includes the documented 1-CPU/1024M and 4-CPU/2048M profiles. This is not general PE compatibility or complete supervisor/user isolation hardening. |
| **8c-1 — Compiler-produced PE and imports** | Compiler-produced PE32+ fixture and directory policy, DIR64 base relocations, and allowlisted import/IAT routines. | **PARTIALLY IMPLEMENTED / HOST-TESTED** at the `zero-pe` library layer; not integrated into the kernel or validated by an 8c-1 QEMU execution path. Minimal NTDLL/Console I/O and the end-to-end gate remain open. |
| **8c-2 — GPU and audio compatibility** | GPU 3D and audio support. | **LOCKED / NOT STARTED**. |
| **9 — Hardware isolation and IOMMU** | VT-d/AMD-Vi, DMA isolation, driver lifecycle, and broader hardware validation. | **PLANNED** — the IOMMU gate must pass before any DMA-capable driver moves to Ring 3. |
| **10 — Security and clean-room gate** | SMEP/SMAP, audited user-memory access, fuzzing, Miri, and complete policy validation. | **PLANNED** — SMEP/SMAP remain explicitly deferred. |
| **11 — AURORA daily-driver UX** | Mature compositor, window management, accessibility, and measured UI reliability. | **PLANNED** — separate from the ZERO OS kernel. |
| **12 — Safe installer and release 1.0** | Live USB installer, signed A/B updates, reproducible release artifacts, and rollback. | **PLANNED**. |

### TRIAD-0 assurance workstream

TRIAD-0 is a complementary engineering-assurance roadmap, separate from the product-stage roadmap above. As of 2 January 2027, **Phases 0–3 are DONE**. Phase 3 (host-side `proptest` / `goblin` differential oracle) is **VALIDATED** by PR #58: all five required parser tests passed in PR CI #393 (7/7, run [53236055305](https://github.com/DharuWitjaksono/zero-os/actions/runs/53236055305)); post-merge CI #394 also passed 7/7 on `main` at `9fcacfb` (run [53238642230](https://github.com/DharuWitjaksono/zero-os/actions/runs/53238642230)). Cross-stage D1 (DIR64 relocation-target overlap validation) and D2 (import/IAT write-overlap validation) are **CLOSED / VALIDATED** at the `zero-pe` library layer by PRs #60 and #61. DOC4 (cargo-deny advisory, license, and source checks) is **CLOSED / VALIDATED** by PR #63; post-merge CI #409 passed 7/7 on `main` at `313df34` (run [53279265704](https://github.com/DharuWitjaksono/zero-os/actions/runs/53279265704)). PR #64 separately upgraded smoltcp/heapless and was merged and validated at `d85f084` (PR CI run [53276110348](https://github.com/DharuWitjaksono/zero-os/actions/runs/53276110348) and post-merge CI #407, both 7/7). These results do not claim kernel integration or Stage 8c-1 end-to-end QEMU validation. DOC5 (`SECURITY.md`) and Phase 4 / D4 (Kani/Verus evaluation) remain **DEFERRED**; Phase 5 (incremental removal of historical kernel `static mut` declarations and further supply-chain hardening) remains **OPTIONAL**. See Sections 4.3–4.4 of the [TRIAD-0 Blueprint](docs/TRIAD-0_BLUEPRINT_v1.0.md) and the [Global Deferred-Work Ledger](todo/DEFERRED_WORK.md) for evidence and scope boundaries.

For volatile GitHub state, including the current main SHA, merged PRs, CI run IDs, branch list, and repository ruleset, see the dated [Repository Status Snapshot](docs/REPO_STATUS_SNAPSHOT.md). Do not treat that snapshot as a live dashboard.

## Documentation map

- [Documentation index](docs/DOCUMENTATION_INDEX.md) — canonical navigation and document ownership.
- [Master Blueprint v2.5](docs/MASTER_BLUEPRINT_v2.5.md) — canonical architecture and stage roadmap.
- [TRIAD-0 Blueprint v1.0](docs/TRIAD-0_BLUEPRINT_v1.0.md) — complementary engineering-assurance roadmap for unsafe/static-mut budgets, host-side differential testing, and isolated formal verification; it does not replace the Master Blueprint or subsystem specifications.
- [DESIGN.md](DESIGN.md) — current AURORA v0.6 visual and interaction authority.
- [Contributing guide](CONTRIBUTING.md) — contributor workflow and engineering expectations.
- [Repository administration SOP](docs/REPO_ADMINISTRATION.md) — source of truth, PR/CI attribution, snapshot lifecycle, and branch handling.
- [Standard PR Merge SOP v1.3](docs/PR_MERGE_SOP_v1.3.md) — mandatory evidence, audit limits, PR sizing, six merge gates, and post-merge controls for PR #40 onward.
- [Verification contract](docs/VERIFICATION_CONTRACT.md) — required validation evidence and status definitions.
- [Stage 8c-1 specification](docs/stage-08c-1-pe-loader-spec.md) — compiler fixture, directory policy, relocations, imports/IAT, and the host-test/runtime boundary.
- [Stage trackers](todo/README.md) — stage-by-stage work items and acceptance criteria.
- [Global deferred-work ledger](todo/DEFERRED_WORK.md) — cross-stage [DEFER] items and closure gates.
- [Visual evidence index](docs/evidence/README.md) — committed photographs and their evidence limits.
- [Historical plans](docs/MASTER_PLAN_v1.1.md) and [v2.1](docs/MASTER_PLAN_v2.1.md) — archived records, not current status sources.

## Build and verification environment

The repository pins its Rust toolchain in rust-toolchain.toml. CI runs on ubuntu-24.04 with QEMU and OVMF 4 MB.

Typical checks include:

```bash
cargo fmt --all -- --check
cargo test --locked --workspace --exclude uefi-loader --exclude zero-kernel
cargo clippy --locked --workspace --exclude uefi-loader --exclude zero-kernel -- -D warnings
cargo clippy --locked -p uefi-loader --target x86_64-unknown-uefi -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,test-panic" -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,pe-loader-test" -- -D warnings
QEMU_CPUS=1 QEMU_MEM=1024M bash ./scripts/qemu-boot-test.sh
```

The CI workflow also runs the six-case QEMU matrix: 1, 2, and 4 CPUs with 1024M and 2048M RAM. Dependency sources and licensing are checked through cargo-deny according to deny.toml. Passing CI proves only the checks actually run on the exact commit.

## Engineering boundaries

- ZERO OS remains a 100% Rust, no_std, clean-room microkernel project.
- Keep the kernel/system architecture separate from AURORA OS, WinRust, and Horizon Launcher.
- AHCI, NVMe, and VirtIO-net DMA paths remain in Ring 0 until Stage 9 IOMMU support is implemented and validated.
- Stage 8b-3 may execute only the repository-pinned synthetic fixture through its kernel-owned test harness. It does not expose a general PE-loading service.
- SMEP/SMAP are deferred to Stage 10. Do not describe the Stage 8b-3 result as complete supervisor/user isolation.
- Never copy or launder proprietary, GPL, or LGPL implementation code into the MIT core.

## Visual evidence

The repository currently contains four historical monitor photographs associated with the Stage 6 bare-metal closeout. They are not complete desktop screenshots. See the [evidence index](docs/evidence/README.md) for the inventory, stage coverage, and limitations.

## License

MIT. See [LICENSE](LICENSE).
