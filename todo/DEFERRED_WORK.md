# ZERO OS — Global Deferred-Work Ledger

This is the single cross-stage register for non-fatal work deferred under Standard PR Merge SOP v1.3. Every open entry uses the required one-line format:

`ID | closure stage | file or issue number`

Items remain open until the stated gate is satisfied and the implementation/verification evidence is recorded. An item that becomes reachable from an active execution path must be closed in the PR that makes it reachable.

## Open [DEFER] items

- D4 | Post-Stage 8c-1; evaluate `Kani` / `Verus` for capability and page table invariants | `crates/cap`, `crates/vmm`
- DOC5 | Before the project advertises a supported external vulnerability-reporting process | `SECURITY.md`
- DOC7 | Before the next architecture decision is added | `docs/adr/README.md`, `docs/adr/ADR_TEMPLATE.md`, DMA and test-only PE-loader ADRs
- DOC9 | Next CI hardening PR; pin third-party Actions to full commit SHAs and set explicit job timeouts | `.github/workflows/ci.yml`
- DOC10 | Before regenerating or integrating the compiler-produced fixture into the kernel; record and verify the exact compiler version in its provenance | `crates/zero-pe/fixtures/stage8c_hello.rs`, `crates/zero-pe/src/fixture_8c.rs`


## Recently closed items

- D1 | CLOSED / VALIDATED by PR #60: fail-closed rejection of duplicate and overlapping DIR64 fixup targets before image mutation; five regression tests; PR CI #397 PASS 7/7 (run 53249047321) and post-merge CI #398 PASS 7/7 on `b18f1db5b091f2f9c4af625b715ea3ea0dd54290` (run 53251123921). [LOW / DEFER] The prior-entry overlap scan may be O(N²); revisit only for PE32+ workloads with tens of thousands of relocations. Library-validation scope only; no kernel integration claimed | `crates/zero-pe/src/reloc.rs`
- D2 | CLOSED / VALIDATED by PR #61: reject IAT writes overlapping the import directory, ILTs, DLL/symbol names, or other IAT slots. PR CI #399 PASS 7/7 (initial head, run 53252993667); follow-up `9790cad` resolves the P2 quadratic-rescan finding with contiguous descriptor-range checks and a 10,000-import regression; final-head PR CI #400 PASS 7/7 (run 53263492122); post-merge CI #401 PASS 7/7 on `c640e1ab790652582b54be3cf5b74fc3bec3bdcf` (run 53270427180, 4m33s). Library-validation scope only; no kernel integration or Stage 8c-1 QEMU execution claimed | `crates/zero-pe/src/import.rs`
- DOC4 | CLOSED / VALIDATED by PR #63: enables `cargo-deny check advisories licenses sources`; `deny.toml` sets `ignore = []`, `unsound = "all"`, `unmaintained = "all"`, and `include-dev = true`; post-merge CI #409 PASS 7/7 on `313df34a290e75309333a26013e86a48fdada92b` (run 53279265704). This closes the configured cargo-deny check scope only; it is not a claim that all dependencies are vulnerability-free | `deny.toml`, `.github/workflows/ci.yml`
- DOC1 | Closed by the Stage 8c-1 status/specification reconciliation | `README.md`, `docs/MASTER_BLUEPRINT_v2.5.md`, `docs/stage-08c-1-pe-loader-spec.md`, `todo/stage-08-win-compat-locked.md`
- DOC2 | Closed by moving volatile branch/PR/ruleset observations into the dated snapshot | `docs/REPO_STATUS_SNAPSHOT.md`, `docs/REPO_ADMINISTRATION.md`, `todo/stage-08-win-compat-locked.md`
- DOC3 | Closed by linking the global ledger and adding the active-path parser/loader closure check | `.github/pull_request_template.md`, `todo/DEFERRED_WORK.md`
- DOC8 | Closed by registering the retained historical blueprint | `docs/DOCUMENTATION_INDEX.md`
- DOC11 | Closed by the TRIAD-0 documentation correction: remove the incorrect Edition 2024 label, correct the edition-aware lint explanation, remove stale SHA/CI attribution, add the Rattle primary reference, and classify the Gemini report as secondary research input | `docs/TRIAD-0_BLUEPRINT_v1.0.md`
- DOC12 | Closed by converting maintained TRIAD-0 blueprint content to professional US English | `docs/TRIAD-0_BLUEPRINT_v1.0.md`
- D3 | Closed by PR #58: pin `proptest 1.12.0` and `goblin 0.10.7` as `zero-pe` test-only dev-dependencies and lock the graph; CI #393 visibly passed all five required parser/differential tests with `0 ignored` and passed `cargo-deny check licenses sources`; post-merge CI #394 passed 7/7 | `crates/zero-pe/Cargo.toml`, `Cargo.lock`, `crates/zero-pe/tests/parser_properties.rs`, `crates/zero-pe/tests/differential_goblin.rs`
- DOC6 | Closed after repository-settings verification confirmed `delete_branch_on_merge: true`; automatic deletion of merged source branches is already enabled | GitHub repository setting `delete_branch_on_merge`
- TRIAD-1 | Closed by PR #54: the `[require_forbid]` default/comment policy was clarified; the later PR #56 workspace-gate run reports 26/26 workspace members checked | `docs/unsafe_budget.toml`
- TRIAD-2 | Closed by PR #56: the seven remaining budget-0 crates gained `#![forbid(unsafe_code)]`; all 15 budget-0 crates are enabled in `[require_forbid]`. The PR record reports the unsafe-budget script passing across 26/26 workspace members and 50/50 targeted crate tests | `crates/arch`, `crates/boot-info`, `crates/cap`, `crates/pmm`, `crates/shm`, `crates/zero-compositor`, `crates/zero-shell`, `docs/unsafe_budget.toml`

## Ledger maintenance

- Keep volatile SHAs, PR states, branch inventories, and CI run IDs in the dated [Repository Status Snapshot](../docs/REPO_STATUS_SNAPSHOT.md), not in this ledger.
- Use stable file paths and named closure stages. Do not use speculative concerns as merge blockers.
- Remove an open item only after its closure evidence is available; record the completed item in the PR that closes it.
