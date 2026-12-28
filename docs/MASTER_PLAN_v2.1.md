# Master Plan v2.1 — Historical Archive

**Status:** SUPERSEDED by Master Blueprint v2.5.  
**Original planning date:** 25 December 2026.

Version 2.1 consolidated the earlier Stage 1–12 roadmap and bit-level target contracts. It is retained as a historical design checkpoint, not as a source of current repository status.

## Decisions carried forward

- ZERO OS remains a clean-room, 100% Rust, no_std x86-64-first microkernel.
- The kernel/system track remains separate from AURORA OS, WinRust, and Horizon Launcher.
- HIPC, zero-abi, capability policy, and the Service Manager remain explicit contracts.
- The four-level evidence model is preserved: IMPLEMENTED → BUILT → TESTED → VALIDATED.
- DMA-capable drivers must not move to Ring 3 until the Stage 9 IOMMU gate is validated.
- The safe-installer rule prohibits unattended or no-USB destructive installation against the Windows system disk.
- Stage 8 is a staged compatibility roadmap, not a claim of general Windows application support.

## Supersession notes

The v2.1 snapshot predates later changes to BootInfo, the Stage 7 native-app sequence, Stage 8 PE parsing and loading, the AURORA v0.6 design authority, and the repository administration SOP. Detailed technical contracts are maintained in the current subsystem specifications.

Use [Master Blueprint v2.5](MASTER_BLUEPRINT_v2.5.md) for current architecture and stage status, [Documentation Index](DOCUMENTATION_INDEX.md) for document navigation, and [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md) for dated GitHub state. Do not use the historical status tables or CI run IDs from v2.1 for operational decisions.
