---
title: "ZERO OS Master Blueprint"
subtitle: "Canonical architecture and stage roadmap, version 2.5"
author: "ZERO OS Project"
date: "29 December 2026"
lang: "en-US"
---

# ZERO OS — Master Blueprint v2.5

**Canonical architecture and stage roadmap | 29 December 2026**

This document consolidates the ZERO OS architecture, stage roadmap, implementation boundaries, and deferred gates. It is the canonical stable summary of the project. Volatile GitHub state belongs in the [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md).

The complementary [TRIAD-0 Blueprint v1.0](TRIAD-0_BLUEPRINT_v1.0.md) defines an engineering-assurance workstream for unsafe/static-mut budgets, host-only differential testing, and isolated formal verification. TRIAD-0 does not supersede this Master Blueprint, subsystem specifications, or the mandatory PR Merge SOP. Its phase status must be read from the TRIAD-0 document and the global deferred-work ledger.

## 1. Project definition

ZERO OS is an experimental, clean-room, 100% Rust microkernel operating system. The initial target is x86-64; ARM64 is a later platform target after the x86-64 foundation is stable.

The engineering principle is: **heterogeneous in references, homogeneous in engineering discipline.** External projects may inform architecture and observable behavior, but ZERO OS must retain independently implemented contracts, code, tests, and license provenance.

### 1.1 Non-negotiable constraints

- The core is 100% Rust and no_std where specified.
- The kernel is capability-oriented and minimizes the Ring 0 trusted computing base.
- HIPC uses the TLS command zone at 0x100.
- zero-abi is the canonical ABI contract; Service Manager policy is implemented through sm.
- Do not add automatic FFI translation to the kernel or HIPC hot path.
- Keep ZERO OS kernel/systems separate from AURORA OS, WinRust, and Horizon Launcher.
- Do not copy, port, adapt, or launder proprietary, GPL, or LGPL implementation code into the MIT core.
- Keep DMA-capable AHCI, NVMe, and VirtIO-net paths in Ring 0 until the Stage 9 IOMMU gate is implemented and validated.

## 2. Architecture model

| Layer | Responsibility | Boundary |
|---|---|---|
| R0 — Kernel TCB | Trap/syscall/IRQ entry, paging/CR3, PMM, base scheduler, synchronization, LAPIC, capability primitives, and HIPC fast path. | Small, static, carefully reviewed trusted computing base. |
| R1 — Driver adapters | Hardware, MMIO, and DMA access behind explicit interfaces. | DMA drivers remain in Ring 0 until IOMMU isolation is proven. |
| R2 — System services | Service Manager, VFS, network control, capability policy, and resource quotas. | Service lifecycle and authority are explicit. |
| R3 — Pure domain logic | no_std business logic and deterministic host-testable components. | Prefer forbid(unsafe_code); isolate hardware dependencies. |
| R4 — UI and compatibility | AURORA OS, Horizon Launcher, and the staged Windows compatibility track. | Separate from the ZERO OS kernel and systems contracts. |

### 2.1 Status vocabulary

| Status | Meaning |
|---|---|
| IMPLEMENTED | Source code or configuration is present. |
| BUILT | The relevant target builds successfully. |
| TESTED | The relevant automated or manual test passed. |
| HOST-TESTED | Host-side tests passed; no kernel runtime claim is implied. |
| VALIDATED | The named end-to-end or runtime acceptance scenario passed with evidence. |
| SPECIFIED | A design or contract is documented; implementation is not implied. |
| PLANNED | Future work that has not been implemented. |
| DEFERRED | Intentionally postponed behind a named gate. |
| LOCKED | Work must not proceed until its dependency or approval gate is satisfied. |
| UNKNOWN / NOT TESTED | Evidence is absent or insufficient. |

A status applies only to the tested scope. A stage may contain multiple statuses. Never promote a component result to the entire stage without evidence.

## 3. Consolidated stage roadmap

| Stage | Scope | Current status and boundary |
|---|---|---|
| **1 — UEFI boot / RG-01** | UEFI loader, ELF64 validation, BootInfo v3 handoff, serial diagnostics, and QEMU boot acceptance. | **VALIDATED** within the RG-01 QEMU/OVMF scope. |
| **2 — Memory and scheduling** | PMM/VMM, x86-64 paging, CR3, page protections, GDT/TSS/IDT, timer, scheduler, and SMP foundations. | **VALIDATED** within the recorded Ring 0/QEMU scope. Full hardware scalability is not implied. |
| **3 — IPC and capabilities** | Object-handle-rights model, HIPC TLS zone 0x100, and minimal Service Manager. | **VALIDATED** within the recorded kernel self-test scope. |
| **4 — Storage and filesystem** | ACPI tables, shared memory, PCIe ECAM, AHCI, and read-only filesystem discovery. | **VALIDATED (read-only)**. Disk writes, journaling, full AML, and power-loss safety remain deferred. |
| **5 — Networking and drivers** | VirtIO-net, ARP/ICMP, DHCPv4, and TCP tests through smoltcp. | **VALIDATED (Ring 0/QEMU)**. Bare-metal NIC support, DNS/TLS, and Ring 3 DMA isolation are not validated. |
| **6 — Display, shell, and OOBE** | Compositor/shell foundations, four-step OOBE, PS/2 input, bare-metal boot, and workspace switching. | **VALIDATED (limited scope)**. Physical touch, screen-reader integration, hotplug, and physical DPI remain untested. |
| **7 — ABI and native apps** | zero-abi, Service Manager lifecycle, Rights/SHM/syscall contract, zero-monitor, zero-term, zero-settings, and read-only zero-filer. | **VALIDATED (7a–7d; 4/4 apps)** within the recorded QEMU scope. zero-filer remains an in-memory read-only fixture. |
| **8a — Console PE32+ parser** | Read-only PE32+ parser and kernel self-test. | **VALIDATED** within parser and kernel self-test scope. |
| **8b-1 — Strict PE layout validator** | Dedicated validation of PE32+ layout, bounds, alignments, sections, directories, and page permissions. | **HOST-TESTED**. No loader runtime claim follows from this stage alone. |
| **8b-2 — Pure PE mapping plan** | Deterministic no_std 4 KiB mapping operations and zero-fill plan. | **HOST-TESTED**. The mapping plan itself does not mutate page tables. |
| **8b-3 — Test-only kernel PE loader** | PMM/VMM integration, one hash-locked synthetic fixture, transactional rollback, and Ring 3 exit test. | **VALIDATED (functional QEMU scope)** for the repository-pinned fixture and documented QEMU profiles. Not a general PE loader or complete supervisor/user security validation. |
| **8c-1 — Compiler-produced PE and imports** | Compiler-produced PE32+ fixture and directory policy, DIR64 relocations, allowlisted import resolution, and IAT writing. | **PARTIALLY IMPLEMENTED / HOST-TESTED** in `zero-pe`; no kernel integration or 8c-1 QEMU execution validation. Minimal NTDLL/Console I/O and the end-to-end acceptance gate remain open. |
| **8c-2 — GPU and audio compatibility** | GPU 3D and audio support. | **LOCKED / NOT STARTED**, behind 8c-1. |
| **9 — Hardware isolation and IOMMU** | Intel VT-d / AMD-Vi, DMA isolation, hardware driver lifecycle, and wider bare-metal validation. | **PLANNED**. IOMMU is a hard prerequisite before DMA-capable drivers move to Ring 3. |
| **10 — Security and clean-room gate** | SMEP/SMAP, per-CPU feature checks, audited user-memory access, Miri, fuzzing, and complete permission policy. | **PLANNED**. SMEP/SMAP are not validated by Stage 8b-3. |
| **11 — AURORA daily-driver UX** | Mature compositor, window management, accessibility, and measured UI reliability. | **PLANNED** and architecturally separate from the kernel. |
| **12 — Safe installer and release 1.0** | Live USB installer, signed A/B updates, reproducible release artifacts, and rollback. | **PLANNED**. |

## 4. Stage 8 technical boundaries

### 4.1 Stage 8a

Stage 8a parses PE32+ headers and validates the repository's read-only parser contract. It does not map an image, execute a PE in Ring 3, load DLLs, resolve imports, perform relocations, initialize TLS, or provide Win32 APIs.

The Stage 8a parser API must remain backward compatible. Strict Stage 8b rules belong in a separate validator.

### 4.2 Stage 8b profile

The initial executable profile is deliberately constrained:

- One x86-64 PE32+ Console image.
- Fixed ImageBase aligned to 0x10000.
- Complete image range contained in the approved user PML4 window PML4[1..256).
- SectionAlignment exactly 4096 bytes.
- FileAlignment is a power of two in the inclusive range 512 through 65536.
- PE headers are not mapped.
- Section virtual and non-empty raw extents must not overlap.
- BSS is supported and remains zero-filled.
- Empty sections are skipped; VirtualSize = 0 with non-zero raw data is rejected.
- Only RX, RO+NX, and RW+NX are permitted. RWX and unknown combinations are rejected.
- Import, base-relocation, and TLS directories must be exactly empty for the first-loader profile.
- All address and length calculations use checked arithmetic and fail closed.

### 4.3 Stage 8b-3 functional validation

The Stage 8b-3 harness is kernel-owned and test-only. It accepts only the repository-pinned synthetic fixture whose generated bytes and SHA-256 are checked. It has no general PE-loading syscall or service and must not accept caller-supplied PE bytes or user-selected paths.

The loader checks EFER.NXE before claiming NX enforcement, tracks allocations and mappings for transactional failure rollback, and exercises deterministic failures in image-frame allocation, page-table-frame allocation, and leaf mapping. Successful execution exits through the existing SyscallNumber::Exit contract.

**Validation boundary:** this proves the constrained functional test path in the recorded QEMU profiles. It does not prove general Windows application compatibility, full process teardown/reaping, SMEP/SMAP activation, or complete supervisor/user isolation security.

### 4.4 Stage 8c

#### 8c-1 — compiler-produced PE32+ and import/relocation support

The independent Stage 8c-1 contract is documented in [Stage 8c-1 PE Loader Specification](stage-08c-1-pe-loader-spec.md). Its current implementation status is **PARTIALLY IMPLEMENTED / HOST-TESTED** in the `zero-pe` library. It is not yet integrated into a kernel execution path and has no Stage 8c-1 QEMU end-to-end validation.

The current host-side scope consists of:

- A pinned compiler-produced x86-64 PE32+ Console fixture and a fail-closed Stage 8c data-directory policy.
- Base-relocation validation and application for `IMAGE_REL_BASED_ABSOLUTE` padding entries and `IMAGE_REL_BASED_DIR64` fixups, with whole-directory validation before mutation.
- Allowlist-based import resolution and IAT population, with named imports only and ordinal imports rejected.
- Host unit tests for accepted inputs, malformed directories, unsupported relocation types, invalid names, missing allowlist entries, and relocation/import failure atomicity.

The checked-in fixture currently has a non-empty base-relocation directory and an empty import directory. Import resolver tests use a separate synthetic host-test buffer; they do not demonstrate imports in the pinned executable.

The current evidence is limited to the `zero-pe` host-test/build checks in CI. The existing RG-01 QEMU boot matrix does not execute this Stage 8c-1 relocation/import path. Do not describe this work as a kernel PE loader, Ring 3 execution, NTDLL compatibility, or end-to-end Windows Console I/O.

The remaining 8c-1 work includes the minimal NTDLL/Console I/O subset, a reviewed kernel integration contract, and a dedicated QEMU end-to-end acceptance gate. The compiler-produced fixture must retain recorded provenance: compiler version, target triple, flags, source, generator, license, and output hash. The current fixture source documents its target and linker flags, but the exact compiler version is not pinned; see the [global deferred-work ledger](../todo/DEFERRED_WORK.md).

#### 8c-2 — GPU and audio

Stage 8c-2 remains locked until Stage 8c-1's implementation, integration, provenance, and end-to-end acceptance gates are closed. D1/D2 relocation and import integration deferrals must be closed before the corresponding code is connected to the kernel.

## 5. Stage 9 IOMMU and DMA policy

No AHCI, NVMe, xHCI, or NIC DMA-capable driver may move to Ring 3 before the relevant IOMMU is enabled and validated.

- Intel platforms require the ACPI DMAR / VT-d path.
- AMD platforms require the ACPI IVRS / AMD-Vi path.
- Invalid tables, unsupported hardware, or failed activation must fail closed.
- Without validated IOMMU isolation, DMA-capable drivers remain in Ring 0 or in a separately constrained read-only configuration.
- DMA unmapping must include the required IOTLB invalidation and ordering before frames are returned to PMM.
- Driver restart and capability revocation must not permit stale DMA access.

A DMAR check does not validate AMD-Vi. Both hardware paths require their own parser, activation, and runtime evidence.

## 6. Stage 10 security targets

The proposed 64-bit CapHandle is a Stage 10 design target, not the current capability handle implementation. Keep these types distinct:

- zero_abi::Rights(u32): typed rights mask.
- cap::Handle(u32): current generational handle representation.
- CapHandle(u64): proposed packed slot/generation/rights/object-tag representation.

Any conversion into a narrower rights field must use checked conversion; truncation is forbidden. Rights attenuation remains intersection-only.

SMEP and SMAP must be detected and configured on every logical processor. SMAP must not be enabled until all intentional supervisor user-memory accesses use audited access primitives or an equivalent reviewed copy-in/copy-out design. Acceptance must include negative runtime evidence and successful authorized access.

## 7. AURORA separation and UI roadmap

AURORA OS is a separate UI/UX track. DESIGN.md is the current v0.6 visual authority. The historical v1.3 interaction documents are references only and do not override the active palette or identity rules.

The long-term UI acceptance gate includes physical input, screen-reader semantics, display hotplug, mixed-DPI behavior, opaque fallback, performance budgets, memory soak tests, and crash recovery. Stage 6 boot/OOBE validation does not satisfy the complete Stage 11 daily-driver gate.

## 8. Installer and release safety

- Do not use a no-USB installer that can modify the Windows system disk.
- Require a Live USB image, disk identification by stable attributes, explicit confirmation, and dry-run mode before destructive operations.
- A/B update metadata must be validated and signed.
- Failed or incomplete updates must roll back to a known-good slot.
- A release must include reproducible build inputs, checksums, signed artifacts where applicable, and explicit Known Issues.

## 9. Deferred and excluded work

| Item | Status | Gate / constraint |
|---|---|---|
| AHCI/NVMe/virtio DMA migration to Ring 3 | DEFERRED | Stage 9 IOMMU validation. |
| zero-filer write, FAT write, and AHCI write | DEFERRED | Storage write safety, crash consistency, and power-loss testing. |
| pcid separation and full Service Manager failure path | DEFERRED | Stage 7 lifecycle follow-up. |
| Bare-metal retest on pinned Rust 1.101.0 | DEFERRED | Hardware acceptance on the pinned repository toolchain. |
| SMEP/SMAP, per-CPU CPUID/CR4, audited user-memory access | DEFERRED | Stage 10 security gate. |
| Minimal NTDLL/Console I/O and kernel integration of the host-tested PE fixture, relocations, imports/IAT, and runtime acceptance | DEFERRED | Stage 8c-1 implementation and dedicated QEMU acceptance gate. |
| GPU 3D and audio | LOCKED | Stage 8c-2, after 8c-1. |
| Full formal verification | DEFERRED | Evaluate against project maturity and release goals. |
| PDF reproducibility | DEFERRED | Pinned renderer, scripts, filters, and build command are not yet in the repository. |

## 10. Canonical references

- [README](../README.md)
- [Documentation Index](DOCUMENTATION_INDEX.md)
- [Repository Administration SOP](REPO_ADMINISTRATION.md)
- [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md)
- [Verification Contract](VERIFICATION_CONTRACT.md)
- [Stage 7d specification](stage-07d-native-apps-spec.md)
- [Stage 8a specification](stage-08-console-pe-spec.md)
- [Stage 8b specification](stage-08b-pe-loader-spec.md)
- [Stage 8c-1 specification](stage-08c-1-pe-loader-spec.md)
- [Global deferred-work ledger](../todo/DEFERRED_WORK.md)
- [AURORA v0.6 design authority](../DESIGN.md)
- [CI workflow](../.github/workflows/ci.yml)

## Change log

**v2.5 — 28–29 December 2026:** standardized the project documentation in US English; reconciled Stage 8b-3 and Stage 8c-1 status with the available implementation and test evidence; added the independent Stage 8c-1 specification and global deferred-work ledger; clarified the Stage 8c-1 host-test/runtime boundary and the Stage 9/10 deferred security gates.
