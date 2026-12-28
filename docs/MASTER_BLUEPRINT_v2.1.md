# Master Blueprint v2.1 — Historical Archive

**Status:** SUPERSEDED. Retained as an English archival summary, not a live architecture or status source.  
**Original date:** 25 December 2026.

Version 2.1 consolidated the then-current Stage 1–12 roadmap and bit-level target contracts. The original checkpoint predates later changes to BootInfo, Stage 7 native applications, Stage 8 PE parsing and loading, AURORA v0.6, and repository governance.

## Historical architecture direction

- 100% Rust, no_std, clean-room microkernel, x86-64 first.
- Capability-oriented kernel and explicit HIPC / zero-abi / Service Manager contracts.
- A small and static Ring 0 trusted computing base, with DMA-capable drivers isolated behind explicit adapter boundaries.
- A four-level evidence model: IMPLEMENTED, BUILT, TESTED, and VALIDATED.
- A staged roadmap for hardware isolation, security, AURORA UI, safe installation, and release 1.0.

## Historical target contracts

The original blueprint included proposed bit-level contracts for Intel VT-d, NVMe queue entries, SPSC shared-memory rings, capability handles, compositor damage rectangles, and A/B boot metadata. These values were design targets and must not be interpreted as evidence that the related subsystems were implemented or validated at that time.

## Current authority

Use [Master Blueprint v2.5](MASTER_BLUEPRINT_v2.5.md) for current architecture, implementation status, and deferred gates. Use subsystem specifications for detailed contracts and [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md) for dated GitHub state. The original version history remains available through Git commit history.
