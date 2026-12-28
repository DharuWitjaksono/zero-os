# Stage 8b — Strict PE32+ Layout Validation & Minimal Loader

- **Status:** 8b-1 HOST-TESTED; 8b-2 HOST-TESTED; 8b-3 VALIDATED for the constrained functional QEMU harness. See Section 8 and the dated Repository Status Snapshot for exact merged PR and CI evidence.
- **Repository checkpoint:** see `docs/REPO_STATUS_SNAPSHOT.md`. This specification does not freeze the current main SHA or PR head.
- **Scope:** one fixed-base `x86_64` PE32+ Console executable, no imports, no relocations, no TLS, executed in Ring 3.
- **Boundary:** Stage 8a is VALIDATED/CLOSED. Stage 8b-1 and 8b-2 are HOST-TESTED. Stage 8b-3 has functional QEMU/Ring 3 evidence for the single pinned synthetic fixture only; it is not general Windows compatibility or complete supervisor/user isolation validation.

## 1. Scope

Stage 8b is split into three reviewable, ordered PRs:

1. **8b-1 — strict layout validator in `zero-pe`.** Add a separate Stage 8b validator; preserve the Stage 8a parser API and behavior.
2. **8b-2 — pure mapping plan.** Add a deterministic `no_std` mapping-plan layer with no `unsafe`, no PMM/VMM dependency, and no page-table mutation.
3. **8b-3 — kernel loader and Ring 3 QEMU self-test.** Integrate the plan with PMM/VMM and prove execution at **1 CPU / 1024M** and **4 CPU / 2048M**.

This is a constrained first-executable profile, not a general Windows loader.

## 2. Locked architecture decisions

### 2.1 `ImageBase` and user VA

- `ImageBase` **MUST** be aligned to `0x10000` (64 KiB).
- Compute `image_end = ImageBase.checked_add(SizeOfImage)`. Overflow is a hard failure; wrapping, saturating, or clamping arithmetic is forbidden.
- The complete half-open range `[ImageBase, image_end)` **MUST** be contained in `[0x0000_0080_0000_0000, 0x0000_8000_0000_0000)`.
- This is the lower-half user PML4 window `PML4[1..256)` (indices 1 through 255; the upper bound 256 is exclusive). The image **MUST NOT** touch or map `PML4[0]`, reserved for the current kernel/bootstrap mapping, or cross the exclusive upper VA boundary.
- The first Stage 8b fixture uses fixed `ImageBase = 0x0000_0080_0001_0000`.
- No rebasing or fallback load base is permitted. A different base requires a reviewed specification change.

Validation must check the complete image range, not merely the entry point.

### 2.2 Alignment

- `FileAlignment` **MUST** be a power of two in inclusive range `[512, 65536]`.
- `SectionAlignment` **MUST** equal `4096` exactly.
- Section alignment is therefore 4 KiB, matching the base page size and `vmm::map_4k`.
- Other `SectionAlignment` values are rejected. `vmm::map_2m` is not used for PE sections in this profile.

### 2.3 Header and image-size invariants

All calculations use checked arithmetic.

- `section_table_end` is the checked end offset of the complete section table: Optional Header end plus `NumberOfSections * 40`.
- `SizeOfHeaders` **MUST** be non-zero, aligned to `FileAlignment`, `>= section_table_end`, `<= buf.len()`, and `<= SizeOfImage`.
- `SizeOfImage` **MUST** be non-zero and aligned to `SectionAlignment`.
- For each section, calculate the checked virtual end as `VirtualAddress + max(VirtualSize, SizeOfRawData)`.
- `SizeOfImage` **MUST** be `>=` the maximum checked section virtual end.
- Any overflow, truncated table, or failed bound is a hard validation error. No silent fallback is allowed.

### 2.4 Section layout

For every section:

- `VirtualAddress` **MUST** be aligned to `SectionAlignment`.
- Sections **MUST** be in strictly ascending `VirtualAddress` order.
- Virtual extents **MUST NOT** overlap.
- For each section with `SizeOfRawData > 0`, calculate the checked raw interval `[PointerToRawData, PointerToRawData + SizeOfRawData)`. It **MUST** fit inside `buf`.
- For each section with `SizeOfRawData > 0`, `PointerToRawData` **MUST** satisfy `PointerToRawData >= SizeOfHeaders` and `PointerToRawData % FileAlignment == 0`. Pure BSS sections (`SizeOfRawData == 0`) are exempt.
- Non-empty raw-file intervals **MUST NOT** overlap one another.
- PE headers are **NOT** mapped in Stage 8b. The first section **MUST** satisfy `VirtualAddress >= align_up(SizeOfHeaders, 4096)` (using checked arithmetic).
- BSS remains supported: `SizeOfRawData == 0 && VirtualSize > 0`. Its mapped bytes remain zero-filled.
- Empty sections (`VirtualSize == 0 && SizeOfRawData == 0`) are skipped and emit 0 pages.
- **F-01 rule:** Sections with `VirtualSize == 0 && SizeOfRawData > 0` **MUST** be rejected fail-closed rather than clamping copy length to zero bytes.

Virtual-overlap and raw-overlap checks are independent; both are mandatory.

### 2.5 Section permissions and W^X

Only these three combinations are allowed. `MEM_READ`, `MEM_WRITE`, and `MEM_EXECUTE` refer to the corresponding PE section characteristic bits.

- **RX:** `MEM_READ | MEM_EXECUTE`; map `PRESENT | USER_ACCESSIBLE`, not writable, executable (NX clear).
- **RO+NX:** `MEM_READ` only; map `PRESENT | USER_ACCESSIBLE | NO_EXECUTE`, not writable.
- **RW+NX:** `MEM_READ | MEM_WRITE`; map `PRESENT | USER_ACCESSIBLE | WRITABLE | NO_EXECUTE`.

Rules:

- `MEM_WRITE | MEM_EXECUTE` (RWX) **MUST** be rejected.
- Sections without `MEM_READ`, and any permission combination other than the three above, **MUST** be rejected.
- The loader must not silently weaken or strengthen a section's requested protection.
- Before claiming hardware W^X enforcement, the loader **MUST** check that `EFER.NXE` is active at runtime. If NXE is unavailable or inactive, the strict loader fails closed and must not claim NX enforcement.
- Protections are applied at 4 KiB granularity. The exact 4 KiB `SectionAlignment` is the layout constraint for distinct section protections.

### 2.6 SMEP / SMAP security boundary — [DEFER to Stage 10]

**Decision:** SMEP and SMAP are explicitly outside the Stage 8b-1 / 8b-2 / 8b-3 acceptance scope and are deferred to the Stage 10 Security & Clean-Room Gate. Their availability and activation are **not yet verified**. Stage 8b-3 is a functional Ring 3 loader proof, not a claim that the kernel has completed its hardware supervisor-isolation hardening.

**Safety precondition while deferred:** the 8b-3 execution path is a kernel-owned, test-only QEMU acceptance harness and may load only the repository-pinned synthetic PE fixture whose bytes and SHA-256 are verified by CI. It MUST NOT expose a general PE-loading syscall/service, accept a user-selected path or caller-supplied PE bytes, or execute arbitrary/untrusted PE files. Any expansion beyond this single trusted test fixture is blocked until the Stage 10 SMEP/SMAP decision and relevant user-memory access policy are implemented and validated. This restriction limits exposure; it does not make SMEP/SMAP unnecessary or claim equivalent protection.

- The current CI QEMU command line selects `-cpu qemu64` and does not explicitly request or log SMEP/SMAP. Therefore this specification makes no claim that either feature is exposed or enabled by the current CI CPU profile.
- `EFER.NXE` remains mandatory for the Stage 8b-3 W^X claim. NXE does **not** substitute for SMEP or SMAP.
- Stage 10 must detect CPU support on every logical processor using `CPUID.(EAX=7, ECX=0):EBX[7]` for SMEP and `EBX[20]` for SMAP; configure and read back `CR4.SMEP` (bit 20) and `CR4.SMAP` (bit 21) on the BSP and every AP.
- Stage 10 must define an explicit minimum-hardware / unsupported-CPU policy. A hardened profile must not silently claim SMEP/SMAP protection when a feature is unavailable or not active.
- SMAP activation additionally requires audited kernel user-memory access primitives (for example, narrowly scoped `STAC` / `CLAC` accessors or an equivalent reviewed copy-in/copy-out design). All intentional supervisor accesses through user virtual addresses must use that policy; enabling SMAP before this audit is complete is not acceptable.
- Stage 10 acceptance must include negative runtime evidence: supervisor instruction fetch from a user page is blocked with SMEP active; unauthorized supervisor data access to a user page is blocked with SMAP active; an explicitly authorized user-memory access path succeeds and restores the protected state afterward.

Until that Stage 10 gate is validated, Stage 8b-3 QEMU success must be described as **functional loader validation only**, not full supervisor/user isolation security validation.

### 2.7 Data-directory profile: no imports / no relocations / no TLS

The first executable profile requires all three directory entries to be exactly empty:

- Import Directory, index **1**: `VirtualAddress == 0 && Size == 0`.
- Base Relocation Directory, index **5**: `VirtualAddress == 0 && Size == 0`.
- TLS Directory, index **9**: `VirtualAddress == 0 && Size == 0`.

Additional rules:

- A half-zero pair (`VA != 0 && Size == 0`, or `VA == 0 && Size != 0`) **MUST** be rejected.
- Any non-zero pair for these directories **MUST** be rejected; the loader does not ignore or partially process them.
- `NumberOfRvaAndSizes` **MUST** include index 9 (`NumberOfRvaAndSizes > 9`), otherwise validation fails closed because the TLS entry cannot be verified.
- The complete data-directory array claimed by `NumberOfRvaAndSizes` must fit within `SizeOfOptionalHeader`.

This is the first-loader profile, not a claim that PE generally forbids these directories.

### 2.8 Exit ABI

- The first PE executable exits through `zero_abi::SyscallNumber::Exit`, numeric value **4**.
- Its exit path executes x86-64 `syscall` with `RAX = 4`.
- A normal function return from the PE entry point is not an exit contract.
- No new PE-specific exit syscall or Win32 termination API is introduced.

## 3. Stage 8a backward compatibility

Stage 8a is **VALIDATED and CLOSED**:

- Keep `zero_pe::Pe32PlusHeader::parse()` and its Stage 8a behavior intact.
- Do not add Stage 8b strict rules into the existing Stage 8a parse path.
- PR 8b-1 adds a separate Stage 8b API/validator (proposed name: `validate_stage8b`) that receives the parsed header and original input bytes, or an equivalent separately reviewed input contract.
- Stage 8a's **11/11 host tests** and kernel `pe_test` self-test must continue to pass unchanged.
- Do not edit `docs/stage-08-console-pe-spec.md`.

Passing Stage 8a parsing alone does not approve an image for Stage 8b loading.

## 4. PR 8b-3 loader contract

Required order:

1. Run strict Stage 8b validation; reject invalid images before allocating or mapping user pages.
2. Validate the complete target range with the existing `validate_user_range` policy and checked arithmetic.
3. Allocate the required physical frames for 4 KiB image pages.
4. Zero **every complete 4 KiB frame** before copying executable bytes; never expose uninitialized frame contents to Ring 3.
5. Copy only each section's validated raw slice to its corresponding image offset.
6. Leave BSS and all remaining page/frame tail bytes zero.
7. Map prepared frames using `vmm::map_4k` with exact flags derived from the validated section permissions.
8. Enter Ring 3 at the validated entry point with a valid user stack and the established syscall/exit path.

### Failed-load rollback

Loading is transactional. Any failure after allocation begins requires complete rollback:

- Remove every user mapping already installed by the failed load.
- Return every allocated image/data frame to PMM after local invalidation and any required remote TLB shootdown.
- Reclaim page-table frames allocated during the failed mapping; do not leak unreachable intermediate tables.
- Never free kernel-owned or other-process frames.
- Leave no partially mapped image executable or reachable from Ring 3.
- Preserve the original failure cause; surface rollback failure explicitly.

`vmm::unmap_4k` returns the old physical address but does not free it. PR 8b-3 must therefore track allocations and mappings in an auditable ledger or equivalent rollback mechanism, including intermediate page-table frames.

This rollback is mandatory for a **failed load**. Full normal process teardown and a general process page-table/PML4 reaper may be a separate lifecycle PR after 8b-3; that deferral does not weaken failed-load rollback.

### Required failed-load fault-injection evidence

The transactional rollback requirement must be tested, not inferred from the success path:

- Provide deterministic **test-only** fault injection at the Nth PMM image-frame allocation, Nth intermediate page-table-frame allocation, and Nth page-map operation. The hook must not become a production runtime control.
- Exercise every allocation / mapping position for the fixture until the non-failing success case is reached, including at least one late failure after earlier image pages have already been mapped.
- For each injected failure, assert that every user image mapping is absent, every image and intermediate page-table frame allocated by the failed load has been returned, and `pmm.free_frames()` has returned to its pre-load baseline.
- Verify that no kernel-owned or other-process frame is released, the original load error is preserved, and any rollback error is surfaced distinctly rather than hidden.
- Emit a dedicated serial evidence marker for the injected rollback case. Run the kernel-level rollback proof in the required QEMU profiles (**1 CPU / 1024M** and **4 CPU / 2048M**); host-model tests alone are insufficient for the kernel reclamation claim.

### Reproducible clean-room PE fixture provenance

The first executable fixture is a **synthetic test artifact**, not a representative binary emitted by a normal Windows application compiler and not evidence of general compiler compatibility.

- Generate it with a deterministic, repository-owned Rust fixture builder / test source. The builder must construct the PE32+ headers and documented section layout and include the minimal x86-64 exit stub (`mov eax, 4; syscall; ud2`) as explicitly reviewed bytes or clean-room assembly.
- Keep the generator source and exact regeneration command in the repository. Record the pinned toolchain, generator/source SHA-256, generated PE SHA-256, and fixture license/provenance.
- CI must regenerate the fixture and compare the generated bytes / SHA-256 with the checked-in fixture. The expected SHA-256 MUST also be pinned as a literal constant in the fixture test; a test must fail if either the generated digest or the checked-in fixture digest differs from that constant. Do not update the pinned hash merely to accept an unexpected fixture change: require a reviewed fixture/provenance change. Do not download or incorporate a third-party PE executable, proprietary sample, or code derived from a non-clean-room implementation.
- A later compiler-produced compatibility fixture requires a separately documented compiler version, target triple, flags, source, and output hash; it must not silently replace this synthetic first-loader fixture.

## 5. PR boundaries and acceptance criteria

### 8b-1 — strict layout validator

- Add a separate Stage 8b validator; preserve `Pe32PlusHeader::parse()`.
- Validate every decision in Section 2, including checked arithmetic, virtual/raw overlap, directory policy, and exact permissions.
- Add positive and negative host tests for each invariant and boundary.
- No kernel execution, page-table changes, or unsafe code.

### 8b-2 — pure `no_std` mapping plan

- Convert an approved image into deterministic 4 KiB page operations, source byte ranges, zero-fill ranges, and exact page permissions.
- Keep the plan independent of PMM/VMM and physical addresses.
- No `unsafe`, allocator dependency, or kernel page-table mutation.
- Add host tests for page coverage, checked offsets, BSS/tail zero-fill planning, and permission derivation.

### 8b-3 — PMM/VMM loader and Ring 3 test

- Integrate the validated plan with PMM and `vmm::map_4k`.
- Enforce runtime NXE availability before claiming W^X; SMEP/SMAP remain explicitly [DEFER] to Stage 10 under Section 2.6.
- Implement complete failed-load rollback, including intermediate page-table allocations, and pass the allocation/mapping Nth-failure fault-injection matrix in Section 4.
- Execute the repository-generated synthetic no-imports/no-relocs/no-TLS PE32+ Console fixture in Ring 3 with reproducible generator provenance and SHA-256 evidence.
- Prove the `SyscallNumber::Exit = 4` exit path.
- Required QEMU cases: **1 CPU / 1024M** and **4 CPU / 2048M**.
- Preserve Stage 8a parser tests and `pe_test` coverage.

No PR may silently expand the first executable profile.

## 6. Explicitly deferred

- DLL loading and Import Directory/thunk/symbol resolution.
- Base relocations and rebasing.
- TLS directory processing and initialization.
- Win32 GUI and broader Win32 compatibility.
- `vmm::map_2m` for PE section mapping.
- Full normal-process page-table/PML4 reaper. It may be a separate lifecycle PR after 8b-3; failed-load rollback remains mandatory in 8b-3.
- SMEP and SMAP hardware enforcement, per-logical-processor CPUID/CR4 configuration, and audited supervisor user-memory access primitives; explicitly deferred to the Stage 10 Security & Clean-Room Gate (see Section 2.6).

## 7. Clean-room guardrails

- The implementation core remains **MIT-licensed Rust**.
- Base PE/COFF behavior on public format documentation and independently written tests/implementation.
- **LiberNT is a black-box behavioral reference only.** Do not copy, port, adapt, translate, or derive source code from LiberNT.
- Do not copy or launder proprietary, GPL, or LGPL code into the MIT core.
- Behavioral comparison must remain observational and must not introduce borrowed implementation code.

## 8. Current status and evidence boundary

- **8b-1 — HOST-TESTED:** the strict layout validator is merged through PR #28.
- **8b-2 — HOST-TESTED:** the pure no_std mapping plan is merged through PR #29, including the F-01 zero-VirtualSize/raw-data rejection correction.
- **8b-3 — VALIDATED (functional QEMU scope):** the kernel-owned, test-only loader is merged through PR #36. It includes a hash-locked synthetic fixture, an EFER.NXE runtime check, a rollback ledger, nine deterministic allocation/mapping fault-injection cases, Ring 3 execution, and exit through SyscallNumber::Exit = 4.
- **Follow-up coverage:** PR #37 added Clippy coverage for the pe-loader-test feature, a multi-word PMM exhaustion/recovery test, and a real vmm::map_4k AlreadyMapped rollback check. Its PR checks and post-merge main checks passed.

The Stage 8b-3 result does not validate general Windows PE compatibility, imports, relocations, TLS, Win32 GUI, GPU, audio, full normal-process teardown, SMEP/SMAP, or Stage 10 security hardening.

The following layout clarifications remain normative and are implemented by the strict profile: PE headers are not mapped; the first mapped section begins at or above align_up(SizeOfHeaders, 4096); non-empty raw data begins at or after SizeOfHeaders and is FileAlignment-aligned; empty sections are skipped; and VirtualSize = 0 with non-zero raw data is rejected fail-closed.
