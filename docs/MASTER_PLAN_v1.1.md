# Master Plan v1.1 — Historical Archive

**Status:** SUPERSEDED. This document is retained as a historical record and is not a current implementation or status source.  
**Original planning period:** December 2026.

Version 1.1 captured the early ZERO OS roadmap, initial reference matrix, and hardware-safety constraints before the Stage 7 and Stage 8 architecture was implemented.

## Historical decisions retained

- ZERO OS was defined as a public MIT project with a clean-room, Rust-first microkernel direction.
- The initial target platforms were x86-64 UEFI and x86-64 no_std.
- External projects were reference material for architecture and observable behavior only. GPL, LGPL, APSL, and proprietary implementation code were not to be copied into the MIT core.
- The initial hardware plan included a Ryzen 5 3600 / MSI B450M-A PRO MAX II primary test system and a lower-memory Intel cross-vendor candidate.
- The Windows system disk was protected by a read-only safety constraint. Bare-metal AHCI writes were not permitted.
- The roadmap initially planned a system foundation, native applications, and a later Windows compatibility track.

## Supersession

The original Stage 7 naming and execution order were revised. Stage 7 is now tracked as ABI/system foundations and native applications; Windows compatibility is Stage 8. The earlier palette and milestone assumptions were superseded by the AURORA v0.6 design authority and the current Master Blueprint.

For the active architecture, stage status, and deferred gates, see [Master Blueprint v2.5](MASTER_BLUEPRINT_v2.5.md). For historical hardware and validation observations, consult the repository commit history and dated snapshots. Do not treat this document as a live roadmap.
