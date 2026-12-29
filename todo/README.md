# ZERO OS Stage Tracker Index

This index links each stage summary to its detailed tracker and acceptance references. The [Master Blueprint](../docs/MASTER_BLUEPRINT_v2.5.md) is the canonical cross-stage roadmap. All cross-stage non-fatal deferred items belong in the single [Global Deferred-Work Ledger](DEFERRED_WORK.md). Volatile GitHub information belongs in the dated [Repository Status Snapshot](../docs/REPO_STATUS_SNAPSHOT.md).

## Global deferred work

See [DEFERRED_WORK.md](DEFERRED_WORK.md) for the canonical cross-stage `[DEFER]` register. Stage trackers should link to this file rather than duplicate open ledger entries.

## Status by stage

| Stage | Tracker / specification | Current status | Important boundary |
|---|---|---|---|
| **1 — Boot / RG-01** | [RG-01](../docs/research-gates/RG-01.md) | **VALIDATED** — UEFI/ELF64/BootInfo and QEMU + OVMF acceptance. | Does not imply every hardware or release configuration is validated. |
| **2 — Memory and scheduling** | [Stage 2](stage-02-memory-sched.md) | **VALIDATED** — PMM/VMM, paging, page protections, architecture, and scheduler foundations. | Do not infer complete production SMP scheduling from bring-up tests alone. |
| **3 — IPC and capabilities** | [Stage 3](stage-03-ipc-capability.md) | **VALIDATED** — capability model, HIPC TLS 0x100, and minimal Service Manager. | Preserve rights, bounds, and ABI contracts. |
| **4 — Storage and filesystem** | [Stage 4](stage-04-storage-fs.md) | **VALIDATED (read-only)** — ACPI, SHM, PCIe ECAM, AHCI, and filesystem lookup in QEMU. | Disk writes, journaling, full AML, ACPI sleep, and AHCI hardening remain deferred. |
| **5 — Networking and drivers** | [Stage 5](stage-05-network-drivers.md) | **VALIDATED (Ring 0 / QEMU)** — VirtIO-net, ARP/ICMP, DHCPv4, and TCP echo through smoltcp. | Bare-metal NIC, DNS/TLS, IOMMU, and DMA isolation in Ring 3 are not validated. |
| **6 — Display, shell, and OOBE** | [Stage 6](stage-06-display-shell-oobe.md) | **VALIDATED (limited scope)** — bare-metal boot/OOBE and host acceptance models. | Physical touch, screen-reader integration, hotplug, physical DPI, and pinned-toolchain retest remain open. |
| **7 — ABI and native apps** | [Stage 7](stage-07-native-apps.md) · [Stage 7d specification](../docs/stage-07d-native-apps-spec.md) | **VALIDATED (7a–7d; 4/4 apps)**. | zero-filer remains an in-memory read-only fixture; DMA isolation remains a Stage 9 gate. |
| **8 — Windows compatibility** | [Stage 8 tracker](stage-08-win-compat-locked.md) · [8a spec](../docs/stage-08-console-pe-spec.md) · [8b spec](../docs/stage-08b-pe-loader-spec.md) | **8a VALIDATED; 8b-1/8b-2 HOST-TESTED; 8b-3 VALIDATED (functional QEMU scope); 8c LOCKED.** | The 8b-3 test harness supports one repository-pinned synthetic fixture only. It is not general Windows compatibility. |
| **9 — IOMMU and driver isolation** | [Master Blueprint](../docs/MASTER_BLUEPRINT_v2.5.md) | **PLANNED**. | DMA-capable drivers remain in Ring 0 until IOMMU validation. |
| **10 — Security and clean-room** | [Master Blueprint](../docs/MASTER_BLUEPRINT_v2.5.md) | **PLANNED**. | SMEP/SMAP and the full user-memory access policy are not validated. |
| **11 — AURORA daily-driver UX** | [DESIGN.md](../DESIGN.md) | **PLANNED**. | Stage 6 validation does not complete the full AURORA runtime UX. |
| **12 — Safe installer and release 1.0** | [Master Blueprint](../docs/MASTER_BLUEPRINT_v2.5.md) | **PLANNED**. | Safe Live USB, signed A/B update, and reproducible release gates remain open. |

## Tracker maintenance rules

1. Mark an item complete only when the implementation is present on main and evidence satisfies its acceptance criteria.
2. State whether evidence is host-side, QEMU, Ring 3, or bare-metal.
3. Keep deferred work unchecked and name the dependency or reason.
4. Do not copy volatile CI run IDs or PR head SHAs into stable summaries without an observation date.
5. Do not mark a complete stage as evidence that all long-term objectives for that stage are complete.

