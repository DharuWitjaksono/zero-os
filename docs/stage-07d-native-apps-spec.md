# Stage 7d — Native Applications Specification and Dependency Audit

**Status:** VALIDATED for the four application self-tests within the recorded QEMU scope.  
**Applications:** zero-monitor, zero-term, zero-settings, and zero-filer (read-only in-memory fixture).  
**Scope:** application contracts and their dependencies. This specification does not authorize storage writes or DMA driver migration.

## 1. Existing foundation

### zero-abi

The shared ABI crate is no_std and forbids unsafe code. Its documented contracts include:

- ABI_PROTOCOL_VERSION = 1 with fail-closed version checks.
- HipcHeader: 16 bytes, HIPC magic, TLS_IPC_SIZE = 0x100, HIPC_MAX_HANDLES = 8, and HIPC_MAX_INLINE_DATA = 208.
- ShmHeader: 24 bytes, SHM magic, SHM_PAGE_SIZE = 4096, and SECTOR_SIZE_512 = 512.
- Rights(u32) with NONE, READ, WRITE, DUPLICATE, TRANSFER, SIGNAL, WAIT, and ALL = 63.
- SyscallNumber values for Ping, Report, ValidateUserPtr, Exit = 4, and GetRing3IrqCount.
- Explicit AbiError values, including InvalidRightsMask.

### Service and memory contracts

- sm provides ServiceRegistry, ServiceManifest, and ServiceLifecycle.
- Services requiring DMA are rejected fail-closed when IOMMU policy is not satisfied.
- SHM pages are 4096-byte aligned and enforce object identity, bounds, overflow, and READ/WRITE rights checks.

## 2. Application contract matrix

| Application | Core role | IPC / SHM | Minimum rights | Lifecycle | Status |
|---|---|---|---|---|---|
| zero-monitor | Read-only CPU, memory, service, uptime, and IRQ telemetry. | HIPC read-only requests; SHM not required. | READ; SIGNAL/WAIT only when event polling requires them. | requires_dma = false. | VALIDATED in QEMU self-test scope. |
| zero-term | Text terminal and local command parser. | Input and output events; SHM optional for large scrollback. | READ and WRITE through the kernel capability table. | requires_dma = false. | VALIDATED in QEMU self-test scope. |
| zero-settings | Appearance, accessibility, and system configuration. | Key-based configuration requests; SHM not required. | READ and WRITE limited to the configuration namespace. | requires_dma = false. | VALIDATED in QEMU self-test scope. |
| zero-filer | Read-only file and metadata browser backed by an in-memory fixture. | list/stat/open control requests; storage SHM integration deferred. | READ only. | requires_dma = false for this client-side fixture. | VALIDATED in QEMU self-test scope. |

The four application self-tests were exercised in the recorded 1 CPU / 1024M and 4 CPU / 2048M QEMU profiles. These results do not establish FAT32/AHCI/SHM integration or write support for zero-filer.

## 3. Dependency order

1. **zero-monitor:** telemetry-only, independent of VFS write support and DMA.
2. **zero-term:** depends on the console input/output contract and zero-shell integration.
3. **zero-settings:** depends on ShellTheme, Appearance, and OOBE profile contracts. Disk persistence remains deferred.
4. **zero-filer:** depends on a read-only VFS/storage interface. FAT32/AHCI integration and writes remain deferred.

## 4. Deferred items and hard boundaries

- pcid separation of PCI enumeration from drivers and services.
- Full Service Manager max_restarts-to-Failed runtime test.
- Bare-metal USB retest on the pinned Rust 1.101.0 toolchain.
- AHCI root_cluster < 2 hardening.
- zero-filer write support, FAT32 write support, and persistent storage.
- Any migration of AHCI, NVMe, or VirtIO-net DMA to Ring 3 before Stage 9 IOMMU validation.

All application domain logic should remain no_std and host-testable. DMA ownership and hardware access remain outside these application contracts.
