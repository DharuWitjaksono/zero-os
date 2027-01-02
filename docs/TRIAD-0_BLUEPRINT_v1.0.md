# TRIAD-0 Blueprint v1.0

> **Three-Layer Assurance Stack on Rust 1.101.0** — Combining Rust engineering discipline, Blood-inspired ergonomics, and formal-verification concepts for `DharuWitjaksono/zero-os`.

| Metadata | Value |
| --- | --- |
| **Repository baseline** | See the dated [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md) for operational observations. This blueprint does not pin a moving branch SHA or workflow run ID. |
| **Pinned compiler** | `Rust 1.101.0` |
| **Local clone reference** | `E:\zero-os` |
| **Project cadence** | Hobby project; no deadline |
| **Document date** | 2 January 2027 |
| **SOP Acuan** | `docs/PR_MERGE_SOP_v1.3.md` |

## TRIAD-0 Three-Layer Architecture

All ZERO OS production components remain on **Rust `1.101.0`**, without a compiler fork or language migration:

```text
[PILLAR I: RUST CORE]                 [PILLAR II: BLOOD-INSPIRED PATTERNS]    [PILLAR III: FORMAL VERIFICATION]
TCB isolation and guardrails      -->  Ergonomics and property testing     -->  Proofs for selected invariants
- no_std + minimal frame kernel       - Explicit trait injection                  - Kani -> crates/cap
- unsafe-budget baseline              - RAII rollback guards                     - Verus -> crates/vmm
- static_mut budget                    - proptest + shrinking                      - Isolated CI workflow
- #![forbid(unsafe_code)]              - goblin host-side oracle                  - Retain QEMU tests
```

## 1. Executive Summary and Engineering Baseline

**TRIAD-0** is a staged assurance roadmap for `DharuWitjaksono/zero-os` (local clone reference: `E:\zero-os`). It draws selected engineering ideas from **Rust**, **Blood**, and formal-verification research while keeping ZERO OS implementation code on Rust stable `1.101.0`. Referencing an external project does not make it a dependency and does not authorize copying or adapting its implementation code.

| Baseline measure | Recorded value | Evidence boundary |
| --- | ---: | --- |
| **Workspace members covered by the unsafe-budget gate** | `26 / 26` | Baseline evidence from PRs #47–#48; remeasure after workspace membership changes. |
| **Unsafe-token baseline** | `232` | Historical baseline: `64` in `crates/*`, `13` in `boot/uefi-loader`, and `155` in `kernel/zero-kernel`. Re-run the repository script before treating these figures as current. |
| **`static mut` declaration baseline** | `18` | Historical baseline in `kernel/zero-kernel/src/` (`10` production declarations and `8` test declarations). Re-scan before implementation. |
| **GitHub operational state** | Volatile | Current main SHA, PRs, branches, rulesets, workflow runs, and repository settings belong only in `docs/REPO_STATUS_SNAPSHOT.md`. |

> **Evidence boundary:** This blueprint records stable design decisions and bounded phase status, not live GitHub state. Exact branch heads, PR states, workflow run IDs, and repository settings belong in the dated repository snapshot and must be re-queried before operational decisions. A green general CI run does not prove completion of later TRIAD phases.

**Three technical observations shape the implementation plan:**

- **Formal-toolchain isolation:** the cited Kani `0.69.0` and Verus release `0.2026.12.27.fb52791` use toolchains other than the repository-pinned stable `1.101.0`. Formal verification must run in a dedicated workflow or isolated environment; it must not silently change `rust-toolchain.toml` or the seven required repository checks.
- **`SyncUnsafeCell` availability:** in the Rust `1.101.0` source, `core::cell::SyncUnsafeCell` is still marked unstable with feature `sync_unsafe_cell`, tracking issue `#95439`. Do not assume it is available on the pinned stable compiler. Any replacement needs an explicit aliasing, initialization, IRQ, and SMP safety argument.
- **Host-side differential oracle:** PR #58 implements the `zero-pe` parser oracle with pinned `proptest 1.12.0` and `goblin 0.10.7` under `[dev-dependencies]`; `Cargo.lock` records the resolved graph. They are test-only dependencies, not production dependencies of the `no_std` library/kernel path. The test and CI evidence is recorded in Section 4.2.

## 2. Pillar III: Rattle-Inspired Formal Verification over Rust

Kani and Verus are candidates to complement ordinary tests on a small, explicitly selected portion of the code: capability invariants, page-table invariants, and binary-parser boundaries. Rattle informs the conceptual direction—contracts, proof obligations, and a small trusted base—but is not a ZERO OS tool or dependency. Its current status and limitations are documented in Section 6.

### Rattle and AnTT as a conceptual source

Rattle and AnTT provide a reference architecture for contract-driven formal verification; they are not ZERO OS implementation tools or dependencies. This description is grounded in the [official Rattle README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/README.md) at commit `3237c1496bb7566637d2bacf51c67d8c984d4e56`.

The README identifies three relevant repository components:

- **`rattle/`** — the Rattle language, including its compiler, program logic, standard library, and examples.
- **`antt/`** — AnTT, the dependent type theory and proof assistant used to express Rattle contracts and proofs.
- **`x86-model/`** — a formal model of x86 processors and Linux processes, represented in Lean and AnTT.

Rattle functions use `requires` and `ensures` contracts expressed in AnTT. Rattle assigns formal semantics to MIR and lifts function contracts into proof obligations over MIR; its compiler backends are designed to preserve MIR semantics when lowering programs to x86 Linux executables. The upstream threat model describes proof/specification separation: proof terms cannot introduce their own axioms, and specifications cannot depend on proof artifacts. These are properties of the Rattle design, not evidence that ZERO OS has been verified.

### Contract concepts mapped to Rust, Kani, and Verus

ZERO OS keeps production implementation code on its repository-pinned Rust toolchain. The adoption target is the **contract discipline**—explicit preconditions, postconditions, invariants, proof obligations, and reviewable assumptions—not Rattle's language, compiler, proof checker, or machine model.

| Rattle / AnTT concept | ZERO OS contract meaning | Kani — model checking over Rust | Verus — deductive verification over Rust |
|---|---|---|---|
| `requires` | State the preconditions a caller must satisfy before an operation. | Constrain a proof harness to the intended input domain; review assumptions carefully and test excluded/invalid inputs separately so a precondition cannot hide them. | Express the function precondition and prove that the implementation is correct when that precondition holds. |
| `ensures` | State the observable postcondition after a successful operation. | Assert the required post-state property in the harness or use supported function-contract mechanisms. | Express the postcondition and prove that the implementation establishes it from the precondition. |
| Invariants | State properties that must remain true across capability, ownership, and page-table state transitions. | Check invariant assertions over the states and executions represented by the harness. | Prove invariant preservation using specifications, loop invariants, and supporting lemmas. |
| Proof obligations | Turn each contract clause and invariant-preservation claim into an explicit verification target. | Model-check the selected harness assertions and inspect counterexamples or inconclusive/resource-limited outcomes. | Discharge deductive verification conditions generated from the Rust function specifications and proof annotations. |
| Proof separation | Keep implementation, specification, proof artifact, and trusted assumptions separately reviewable. | Keep harnesses and assumptions explicit; a passing harness covers only the paths and properties represented by that harness. | Keep specifications and proof annotations reviewable; a proof establishes the written specification, not that the specification captures the intended policy. |

**Division of work:** use Kani first for selected bit-precise, finite-state, and input-space checks where harness exploration and counterexamples are useful. Use Verus where a deductive argument for a reusable invariant or function contract is required. Official descriptions: [Kani model checking and proof harnesses](https://model-checking.github.io/kani/getting-started.html) and [Verus specifications](https://verus-lang.github.io/verus/guide/specs.html).

Candidate boundaries are `crates/cap` first and selected `crates/vmm` invariants later. At this baseline, the `crates/vmm` package is already declared as a workspace member in the root `Cargo.toml`; the later-stage proposal concerns formal verification of selected invariants, not creation of the crate. Neither tool is claimed to be integrated or to have proved these crates.

Hardware effects remain explicit proof boundaries. `asm!`, `global_asm!`, interrupt entry/exit, CR3 changes, `invlpg`, MMIO, DMA, and device behavior are not proved merely because a surrounding Rust wrapper passes a harness or deductive proof. A stubbed hardware operation proves only the modeled stub contract. Any proof must state which hardware effects are abstracted, which assumptions are introduced, and which tests cover the concrete path.

### Rattle and AnTT status — research references only

The pinned Rattle README labels Rattle **Research preview**, **not maintained**, and **not accepting contributions**. It states that Rattle is **not security audited** and must not be used for deployment or verification of untrusted or malicious code. The pinned [AnTT README](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/antt/README.md) independently labels AnTT **Research preview**, **not maintained**, and **not accepting contributions**. The Rattle README says Rattle and AnTT have known holes; the [upstream threat model](https://github.com/anthropics/rattle/blob/3237c1496bb7566637d2bacf51c67d8c984d4e56/rattle/docs/THREAT_MODEL.md) documents known soundness failures, including stale AnTT caches that have accepted false statements and custom-axiom cases used to verify false contracts. It also describes source edits during builds, misleading contracts, unlinked libraries, and front-end miscompilations.

Accordingly, Rattle and AnTT are **conceptual references only** and must not become ZERO OS production dependencies, build dependencies, or required CI gates. Do not transfer Rattle's guarantees to ZERO OS: they depend on Rattle's own compiler, proof assistant, contracts, trusted base, and environment assumptions. Its `x86-model/` models x86 and Linux; it is not a verified model of ZERO OS, QEMU+OVMF, or the physical machines used by this project.

| Dimensi Teknis | Kani `0.69.0` (`model-checking/kani`) | Verus `0.2026.12.27.fb52791` (`verus-lang/verus`) |
| --- | --- | --- |
| **Pinned toolchain** | `beta-2026-12-22` (Rust 1.102 beta; `RUSTC_BOOTSTRAP=1` is an internal implementation detail). Recheck the official release notes before selecting the stable Kani toolchain. | `1.100.1-x86_64-unknown-linux-gnu` in the cited release `rust-toolchain.toml`; this differs from ZERO OS stable `1.101.0`. |
| **Candidate: `crates/cap`** *(priority 1)* | A practical first candidate. Harnesses use Rust-like test functions and `kani::any()`. Review vacuity checks, induction, and counterexample quality for the pinned release. | Strong for unbounded mathematical specifications using `spec fn`, `int`, and `nat`, but proof annotations and lemma maintenance may cost more. |
| **Candidate: `crates/vmm`** *(later stage)* | Limited for hardware-facing paths: `asm!`, unaligned access, and concurrency need careful stubbing or must remain outside the proof boundary. CR3, `invlpg`, and MMIO operations must not be represented as proved hardware behavior when stubbed. | Potentially stronger for page-table invariants. The cited CortenMM/Asterinas work is relevant research, but it does not prove ZERO OS implementation. Verify `transmute` support against the exact release. |
| **`asm!` and `global_asm!`** | Not a suitable direct proof boundary for hardware assembly. Keep hardware effects behind reviewed interfaces and test doubles. | Hardware intrinsics and assembly boundaries require explicit treatment; do not claim them proved by default. |
| **Statics, allocation, and floating point** | Support varies by construct and tool version. Confirm the exact Kani feature matrix before adding a harness. | Support varies by construct and tool version. Confirm the exact Verus feature matrix before adding a proof. |
| **Raw pointers and atomics** | Partial support; aliasing, alignment, and concurrency limitations must be reflected in the harness boundary. | Raw pointers and casts have restrictions; atomics and concurrent proofs depend on the supported `vstd` interfaces. |
| **`#![no_std]` support** | Do not infer support for the exact ZERO OS target from generic crate support; prove the minimal candidate with a local prototype. | Do not infer support for the exact ZERO OS target from generic crate support; prove the minimal candidate with a local prototype. |
| **External case studies** | s2n-quic, Firecracker, Cedar, and the ASE 2026 Kani paper provide background, not evidence about ZERO OS. | CortenMM/Asterinas, Atmosphere, and VeriSMo provide background, not evidence about ZERO OS. |

### Isolated CI pattern (keep ZERO OS `rust-toolchain.toml` unchanged)

Run formal-verification jobs in a dedicated workflow such as `.github/workflows/triad-verify.yml` so they do not affect the seven required checks. Pin third-party actions to full commit SHAs before production use; start with a small proof per pull request and measure larger scheduled harnesses separately.

```yaml
jobs:
  kani-cap:
    runs-on: ubuntu-24.04
    permissions:
      security-events: write   # Optional, only if SARIF output is uploaded.
    steps:
      - uses: actions/checkout@v4
      - name: Run Kani on cap crate
        uses: model-checking/kani-github-action@v1  # Pin to a reviewed full commit SHA before production.
        with:
          kani-version: '0.69.0'
          working-directory: './crates/cap'
          command: 'cargo-kani'
```

> **Specification problem and evidence gap:** a formal proof establishes that an implementation satisfies the written specification under the proof system's assumptions. It does not establish that the specification accurately models the hardware, ABI, or intended policy. Public benchmark data for Kani/Verus execution time on ZERO OS `crates/cap` and `crates/vmm` is not available; measure runtime and resource use in a local prototype before setting CI budgets.

### TCB and evidence boundaries

Keep three distinct assurance layers in every TRIAD-0 claim and verification record:

1. **Mathematical assurance — Kani and Verus.** A Kani model-checking result or Verus deductive proof supports only the properties stated by the assertions/specifications for the exact code, harness, and proof boundary checked, under the verifier's semantics and declared assumptions. It does not establish that the specification is complete or correct, prove unmodeled code, or automatically cover assembly, interrupts, MMIO, DMA, firmware, and processor behavior. Record the verifier, its compiler/front-end or intermediate representation, solver/checker, harness assumptions, and exact source revision relevant to each result.

2. **Trusted translation and models — compiler, frontend/MIR, and machine model.** A proof over an intermediate representation does not independently prove that source code was translated into the intended representation. Rattle explicitly treats its source-to-MIR frontend as trusted; its threat model also identifies AnTT's kernel, elaborator, caches, interfaces, and x86/Linux machine model among trusted components or assumptions. The upstream README says the model's match with real x86/Linux systems is tested, not proved. ZERO OS must document corresponding assumptions for its own Rust compiler/toolchain, verifier frontend and intermediate representation, boot code, hardware abstractions, and CPU/platform model. Neither Rattle's MIR nor `x86-model/` is an independently verified ZERO OS model.

3. **Execution evidence — QEMU+OVMF and bare-metal.** QEMU+OVMF runs and physical bare-metal runs are execution tests and integration observations on the exact emulator, firmware, CPU, board, devices, and configuration exercised. They can expose failures outside an abstract proof boundary, but they are not mathematical proofs and do not establish behavior for every input, schedule, firmware implementation, or hardware variant. Conversely, a Kani/Verus PASS does not replace boot and hardware execution tests.

Use explicit evidence labels: **SPECIFIED** means the contract exists; **KANI-CHECKED** or **VERUS-PROVED** means the named property passed within the recorded proof boundary; **QEMU+OVMF-TESTED** and **BARE-METAL-TESTED** mean the stated execution configuration was observed to pass. Never collapse these into a generic “formally verified” or “hardware verified” status.

## 3. Pillar I: Removal of the 18 `static mut` Declarations (Rust 2021 Edition)

The inspected `kernel/zero-kernel` and `crates/zero-pe` manifests declare `edition = "2021"`. The `static_mut_refs` lint is edition-sensitive: it is `warn` by default through Edition 2021 and `deny` by default in Edition 2024. Because these inspected ZERO OS packages use Edition 2021, any immediate policy that requires this lint to fail the build must enable it explicitly (for example, with a crate-level lint attribute or an equivalent compiler lint setting). A future Edition 2024 migration is a separate project decision, not a prerequisite for TRIAD-0. The historical baseline contains 18 declarations in `kernel/zero-kernel/src/`:

- `arch_x86.rs` (4)
- `main.rs` (3)
- `sched_test.rs` (3)
- `ring3_test.rs` (2)
- `ahci_test.rs`, `fb.rs`, `pe_loader_test.rs`, `percpu.rs`, `shm_test.rs`, and `smp.rs` (1 each)

| Replacement pattern (stable Rust `1.101.0`) | Aliasing / IRQ / SMP considerations | Runtime / code cost | Candidate use in `zero-kernel` |
| --- | --- | --- | --- |
| **Local `SyncCell<T>` wrapper** (`#[repr(transparent)]` over `UnsafeCell`) | Requires a complete manual safety argument; incorrect use can permit aliasing or data races. It is not a stable substitute with automatic synchronization. | No runtime overhead; similar to `static mut`. | Single-threaded test state or hardware tables fully initialized before IRQ/SMP activation. |
| **`MaybeUninit<T>` plus lock / `Once`** | Avoids treating uninitialized memory as a valid value; still requires a correct one-time initialization and read protocol. | No cost after initialization, apart from synchronization checks. | Boot buffers and GDT/IDT/TSS setup in `arch_x86.rs`; early state in `main.rs`. |
| **IRQ-safe mutex** (`cli` + spin + restore `RFLAGS`) | Must prevent SMP races and same-core IRQ re-entrancy/deadlock. Interrupt state must be restored exactly. | Atomic operations plus interrupt-flag save/restore. | `fb.rs` if logger, panic, and IRQ paths share framebuffer state; shared queues in `smp.rs`. |
| **Once-style initialization** (`AtomicU8` + `MaybeUninit`) | Suitable for write-once/read-many state with correct `Acquire`/`Release` ordering; readers must receive only valid shared references. | Low overhead after initialization. | Global configuration in `main.rs`, GOP metadata in `fb.rs`, and AP descriptors in `smp.rs`. |
| **Per-CPU storage through `GS_BASE`** (MSR `0xC000_0101` and `swapgs`) | Avoids cross-core sharing for per-CPU data, but still requires correct atomic/`Cell` use and protection against nested IRQ access on the same core. | Minimal per-CPU access and reduced cache-line bouncing. | Core ID, current task, kernel stack, and scratch TLS in `percpu.rs`. |

### Proposed refactoring order (no deadline)

1. **Test modules (8 declarations):** prefer stack-local variables or atomics; use a test-only wrapper only when its invariant is documented.
2. **`fb.rs` (1):** move write-once GOP metadata to one-time initialization; protect shared writers with an IRQ-safe primitive where required.
3. **`main.rs` (3):** separate early-boot write-once state from state shared after IRQ/SMP activation.
4. **`smp.rs` (1):** use atomics for simple AP bring-up state, or a reviewed IRQ-safe lock for compound state.
5. **`percpu.rs` (1):** use cache-line-aware per-CPU slots via `GS_BASE`, with protection against nested IRQ access.
6. **`arch_x86.rs` (4):** highest-risk area (GDT/IDT/TSS/IST). Preserve stable `#[repr(C)]` layouts and `'static` addresses; complete mutation before `sti` where possible, or protect post-boot updates such as `TSS.rsp0` through per-CPU state.

## 4. Pillar II: `proptest` and the `goblin` Differential Oracle (`zero-pe`)

PR #58 implements the host-side test oracle with `proptest 1.12.0` (MIT OR Apache-2.0; declared MSRV `1.88`) and `goblin 0.10.7` (MIT), both pinned under `[dev-dependencies]` in `crates/zero-pe/Cargo.toml`. `Cargo.lock` records the resolved graph. These are test-only dependencies; the PR CI evidence validates the host test targets and does not claim kernel integration. See Section 4.2 for the exact tests and CI boundary.

```toml
# crates/zero-pe/Cargo.toml (implemented by PR #58)
[dev-dependencies]
goblin = "=0.10.7"
proptest = "=1.12.0"
```

### Structured generators and shrinking

- **Minimal PE32+ builder:** fully random bytes will usually fail at the initial `MZ`, `PE\0\0`, or `0x20b` checks. Generate valid structural scaffolding, then mutate selected fields.
- **Data directories (`DIR_BASERELOC=5`, `DIR_IMPORT=1`, `DIR_TLS=9`):** cover `(0,0)`, half-zero pairs, and RVAs both inside and outside section bounds.
- **RVA/VA overflow:** test `ImageBase` near the approved PML4 range and `VAddr + VSize` / `RawPtr + RawSize` near `u32::MAX`.
- **Sections and F-01:** cover unsorted entries, duplicates, overlaps, `VSize == 0 && RawSize > 0`, `RawPtr < SizeOfHeaders`, unaligned values, RWX mutations, and truncation.

### Three asymmetric invariants and deterministic replay

- **No panic:** neither `zero-pe` nor `goblin` may panic on generated input.
- **Acceptance subset:** whenever `zero-pe` returns `Ok(plan)`, `goblin::pe::PE::parse()` must also succeed, with consistent `image_base`, entry point, and section boundaries.
- **Explicit rejection:** input with RWX, non-empty `DIR_TLS`, or illegal headers must be rejected by `zero-pe` with an exact error-variant assertion (`assert_eq!`), not a generic `.is_err()`.
- **Deterministic replay:** `proptest` supports replay through `PROPTEST_RNG_SEED`. No failing case or regression file was generated by the passing CI run; preserve a replay seed and commit a minimized regression case if a future run finds one.

## 4.1 Verification Record (31 December 2026)

The following claims were checked against the cited primary sources. This record verifies the cited metadata and compiler source only; it does not establish that Kani, Verus, `proptest`, or `goblin` has been integrated into ZERO OS CI.

| Claim | Verified result | Primary source |
|---|---|---|
| ZERO OS compiler and edition | `rust-toolchain.toml` pins `1.101.0`; the inspected `zero-kernel` and `zero-pe` manifests declare Edition `2021`. | [`rust-toolchain.toml`](../rust-toolchain.toml) · [`zero-kernel/Cargo.toml`](../kernel/zero-kernel/Cargo.toml) · [`zero-pe/Cargo.toml`](../crates/zero-pe/Cargo.toml) |
| Verus release `0.2026.12.27.fb52791` toolchain | Its pinned Rust channel is `1.100.1`; this is separate from ZERO OS's `rust-toolchain.toml` (`1.101.0`). | [Verus release tag](https://github.com/verus-lang/verus/releases/tag/release/0.2026.12.27.fb52791) · [tagged rust-toolchain.toml](https://raw.githubusercontent.com/verus-lang/verus/release/0.2026.12.27.fb52791/rust-toolchain.toml) |
| proptest `1.12.0` MSRV | `rust-version = "1.88"` in the release manifest. | [proptest v1.12.0 manifest](https://github.com/proptest-rs/proptest/blob/v1.12.0/proptest/Cargo.toml) · [crates.io release](https://crates.io/crates/proptest/1.12.0) |
| `core::cell::SyncUnsafeCell` in Rust `1.101.0` | Still unstable, feature `sync_unsafe_cell`, tracking issue #95439. | [Rust 1.101.0 core cell source](https://github.com/rust-lang/rust/blob/1.101.0/library/core/src/cell.rs) |

The 31 December source-metadata record above is distinct from implementation evidence. PR #58 locks the selected versions in `Cargo.lock`; its CI #393 run passed `cargo-deny check licenses sources`. This command did not run advisory checks. The implementation and test boundary are recorded below.
## 4.2 Implementation and CI Verification (2 January 2027)

PR #58 (`9fcacfb45c542e3fd0289a916ac3c6d5ab0b67cc`) completed the Phase 3 host-side differential oracle. The exact test-only dependency pins are `proptest = "=1.12.0"` and `goblin = "=0.10.7"` in `crates/zero-pe/Cargo.toml`; the committed `Cargo.lock` records the resolved graph.

PR-head CI #393 (run [53236055305](https://github.com/DharuWitjaksono/zero-os/actions/runs/53236055305), head `9d7de1dd361a668373eab9531beb82c3f2810c27`) passed 7/7 jobs. The `rust-checks` log explicitly records all five required tests as passed, with `0 ignored`:

- `arbitrary_byte_slices_do_not_panic`
- `single_byte_mutations_of_valid_fixture_do_not_panic`
- `stage8b_synthetic_fixture_matches_goblin`
- `stage8c_compiler_fixture_matches_goblin`
- `goblin_differential_survives_section_payload_mutations`

The same CI run passed `cargo-deny check licenses sources`; it did not run the `advisories` check. Post-merge CI #394 (run [53238642230](https://github.com/DharuWitjaksono/zero-os/actions/runs/53238642230)) passed 7/7 jobs on `main` at `9fcacfb45c542e3fd0289a916ac3c6d5ab0b67cc`.

**Status:** Phase 3 / D3 is **DONE / VALIDATED** for the host-side parser property and Goblin differential test scope. This does not integrate relocation/import processing into the kernel. D1 and D2 are now separately **CLOSED / VALIDATED** for their `zero-pe` library overlap-validation contracts; see Section 4.3. Kernel integration and Stage 8c-1 end-to-end execution remain unvalidated.

## 4.3 D1 and D2: Relocation-target and IAT-write overlap validation (2 January 2027)

D1 and D2 are **CLOSED / VALIDATED** for the library-level contracts described below. Validation means the named `zero-pe` routines reject the documented overlapping ranges before image mutation, within the host-test and CI scope recorded here. It does not mean the routines are integrated into the kernel, that general PE compatibility is complete, or that Stage 8c-1 has a QEMU/Ring 3 execution path.

### D1 — DIR64 relocation target overlap (`crates/zero-pe/src/reloc.rs`)

- **PR #60** merged at `b18f1db5b091f2f9c4af625b715ea3ea0dd54290` (2 January 2027, 04:57:39 UTC). It adds fail-closed detection of duplicate and partially overlapping 8-byte DIR64 fixup targets in pass 1, before image mutation, using zero-allocation `no_std` logic.
- Five regression cases cover duplicate targets, partial overlap, cross-block overlap, adjacent non-overlap, and duplicate targets when `delta == 0`.
- **PR CI #397** passed 7/7 on head `81b9cfef658d193fb803ae572959ff7865e37ff5` (run [53249047321](https://github.com/DharuWitjaksono/zero-os/actions/runs/53249047321), 4m35s). **Post-merge CI #398** passed 7/7 on merge commit `b18f1db5b091f2f9c4af625b715ea3ea0dd54290` (run [53251123921](https://github.com/DharuWitjaksono/zero-os/actions/runs/53251123921), 4m34s).
- **[LOW / DEFER]** The prior-entry overlap scan can be O(N²). Revisit only if future workloads need to process PE32+ images containing tens of thousands of relocations; this is not a current closure blocker.

### D2 — Import/IAT write overlap (`crates/zero-pe/src/import.rs`)

- **PR #61** merged at `c640e1ab790652582b54be3cf5b74fc3bec3bdcf` (2 January 2027, 08:10:11 UTC). Validation rejects IAT writes that overlap the import directory, ILT slots (including terminators), DLL/symbol-name bytes, or other IAT write slots.
- **PR CI #399** passed 7/7 on the initial head `c3ab8d85d9dc5f05872198f569c939236bc478bb` (run [53252993667](https://github.com/DharuWitjaksono/zero-os/actions/runs/53252993667), 4m27s). The P2 review finding on repeated quadratic thunk/name rescans was addressed by follow-up commit `9790cadfb12459c103c434ee05ae7d22f9a6d400`: validation now checks contiguous descriptor ranges with O(T × D + D²) work, zero allocation, `no_std`, and `#![forbid(unsafe_code)]`; the added `validates_large_import_table_without_quadratic_rescan` regression covers 10,000 imports. The Graphify P2 thread is resolved/outdated.
- **Final-head PR CI #400** passed 7/7 (run [53263492122](https://github.com/DharuWitjaksono/zero-os/actions/runs/53263492122), 4m45s). **Post-merge CI #401** passed 7/7 on `main` at `c640e1ab790652582b54be3cf5b74fc3bec3bdcf` (run [53270427180](https://github.com/DharuWitjaksono/zero-os/actions/runs/53270427180), 4m33s).

**Closure boundary:** D1/D2 are validated at the `zero-pe` library layer only. The kernel does not yet consume these routines, and this record does not claim Stage 8c-1 end-to-end QEMU execution, general PE runtime compatibility, or formal proof.

## 4.4 DOC4: cargo-deny advisory and dev-dependency audit (2 January 2027)

DOC4 is **CLOSED / VALIDATED** by PR #63. The workflow now runs `cargo-deny check advisories licenses sources`; `deny.toml` records `ignore = []`, `unsound = "all"`, `unmaintained = "all"`, and `include-dev = true`. Post-merge CI #409 (run [53279265704](https://github.com/DharuWitjaksono/zero-os/actions/runs/53279265704)) passed 7/7 on `main` at `313df34a290e75309333a26013e86a48fdada92b`.

This closes the cargo-deny advisory/license/source-check task only. It does not establish that every dependency is vulnerability-free, nor does it close DOC5 (`SECURITY.md`) or D4 (Kani/Verus evaluation for `crates/cap` and `crates/vmm`); both remain **DEFERRED** in the Global Deferred-Work Ledger.

## 5. TRIAD-0 Roadmap (One PR = One Target)

TRIAD-0 is an independent assurance workstream and may proceed after its named prerequisites are met. It has no deadline and must not combine unrelated subsystems in one PR (per `docs/PR_MERGE_SOP_v1.3.md`).

| Phase | Status | Main deliverable | Acceptance criteria / evidence |
| --- | --- | --- | --- |
| **Phase 0** | `DONE` | Fail-closed unsafe-budget gate covering all `26/26` workspace members (PRs #47–#48). | The configured workspace-member gate passes fail-closed; consult the PR records for the original evidence and rerun the gate after workspace membership or counting-rule changes. Cross-stage deferred items D1–D4 are tracked separately in the Global Deferred-Work Ledger and are not Phase 0 closure criteria. |
| **Phase 1** | `DONE` | `[static_mut_budget]` enforcement, raw-identifier exclusion, and the `[require_forbid]` policy/comment review. | PR #50 implements the budget gate and raw-identifier exclusion; PR #54 clarifies the default enforcement comment and closes TRIAD-1. Phase 1 closes the policy review; the seven remaining crate attributes were tracked separately under Phase 2. The historical `zero-kernel` baseline remains `18` `static mut` declarations. |
| **Phase 2** | `DONE` | All `15/15` budget-`0` crates declare `#![forbid(unsafe_code)]`, and all 15 are enabled in `[require_forbid]`. | PR #56 adds the attribute to the seven remaining crates and sets all 15 entries to `true`. Its recorded checks report `check_unsafe_budget.sh` PASS across `26/26` workspace members and `15/15` budget-`0` crates, plus `50/50` targeted crate tests. This does not remove `unsafe` from the kernel: the recorded `zero-kernel` baseline remains `155` `unsafe` occurrences and `18` `static mut` declarations. |
| **Phase 3** | `DONE / VALIDATED` | Host-side `proptest 1.12.0` and `goblin 0.10.7` parser/differential oracle in `crates/zero-pe`. | PR #58 locks the test-only dev-dependencies and graph; PR CI #393 visibly passes all five required tests with `0 ignored` and passes `cargo-deny check licenses sources`; post-merge CI #394 passes 7/7. This validates the host-test scope only. D1/D2 are separately CLOSED / VALIDATED for library-level overlap checks by PRs #60/#61 (Section 4.3); kernel integration remains unvalidated. |
| **Phase 4** | `DEFERRED (D4)` | Dedicated `triad-verify.yml`: Kani for a `cap` invariant, then evaluate Verus for `vmm`. | Keep formal-toolchain installation separate from ZERO OS `rust-toolchain.toml` `1.101.0`; begin with one capability invariant and measure runner cost. |
| **Phase 5** | `OPTIONAL` | Incremental removal of the 18 historical `static mut` declarations and supply-chain improvements. | Follow the refactoring order in Section 3; add action pinning, artifact provenance, and explicit disabled-feature documentation where needed. |

### Items requiring local verification before implementation

- Actual Kani `0.69.0` and Verus `0.2026.12.27` execution time on `ubuntu-24.04` for `crates/cap` and `crates/vmm`.
- Exact `no_std` behavior without `std`/`alloc` for the intended Kani and Verus harnesses.
- Whether the proposed `cargo clippy --all-targets --target x86_64-unknown-none` invocation excludes host-only `proptest`/`goblin` development dependencies as intended.
- The exact types and IRQ/SMP contexts of the 18 historical `static mut` declarations, and `goblin 0.10.7` behavior on the ZERO OS F-01 cases.

## 6. Primary Sources

1. Kani Release Notes & Pin Policy — <https://github.com/model-checking/kani/blob/main/RELEASE.md>
2. Kani Rust Feature Support — <https://model-checking.github.io/kani/rust-feature-support.html>
3. Kani: A Model Checker for Rust (ASE 2026) — <https://arxiv.org/html/2607.01504v1>
4. Kani GitHub Action — <https://github.com/model-checking/kani-github-action>
5. Verus Repository & Install Guide — <https://github.com/verus-lang/verus> | <https://github.com/verus-lang/verus/blob/main/INSTALL.md>
6. Verus Feature Support — <https://verus-lang.github.io/verus/guide/features.html>
7. KVerus / CortenMM Case Study (SOSP 2025) — <https://arxiv.org/html/2605.03822v2>
8. Rust `static_mut_refs` lint reference (edition-aware) — <https://doc.rust-lang.org/beta/nightly-rustc/rustc_lint/static_mut_refs/static.STATIC_MUT_REFS.html>
9. Rust `core::cell` source (`SyncUnsafeCell`, issue #95439; Rust 1.101.0) — <https://github.com/rust-lang/rust/blob/1.101.0/library/core/src/cell.rs>
10. `proptest` 1.12.0 & `goblin` 0.10.7 — <https://github.com/proptest-rs/proptest> | <https://github.com/m4b/goblin>
11. Blood repository — <https://github.com/anomalyco/blood>. Blood is an early pre-alpha language project; its README warns that it will change substantially and is not suitable for production use. It is referenced for high-level engineering-pattern inspiration only, not as ZERO OS code or a dependency.
12. Rattle repository — <https://github.com/anthropics/rattle>. The project describes itself as a research preview, not maintained, and not security-audited. It is a conceptual reference only; ZERO OS does not depend on Rattle or claim its proofs.

## 7. Secondary Research Input (Non-Authoritative)

- **Gemini deep-research report:** <https://share.gemini.google/Mhzv00i4RMH3>. This is an AI-generated research input, not a primary source, normative specification, toolchain authority, or independent verification record. Any factual claim derived from it must be checked against the corresponding primary source before being used in this blueprint.

---

**Document boundary:** TRIAD-0 complements the Master Blueprint, subsystem specifications, Verification Contract, global deferred-work ledger, and mandatory PR Merge SOP. It does not supersede them. GitHub operational observations must remain in the dated Repository Status Snapshot and must be re-queried before operational decisions.
