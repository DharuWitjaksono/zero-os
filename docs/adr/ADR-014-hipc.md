# ADR-014: HIPC-Style IPC and Service Manager

- **Decision:** ADOPTED
- **Status:** IMPLEMENTED in the main repository.
- **Evidence:** `crates/hipc`, `crates/zero-abi`, Stage 3 tracker, and the Stage 7 ABI integration.
- **Scope:** HIPC-style message exchange through the 0x100-byte TLS command zone, with explicit ABI contracts and Service Manager mediation through `sm`.

## Decision

ZERO OS uses a HIPC-style IPC contract with a TLS command buffer and explicit message boundaries. Service lifecycle and service discovery are managed through the Service Manager (`sm`). The `zero-abi` crate is the canonical shared ABI contract for message headers, rights, shared-memory metadata, and syscall numbers.

## Constraints

- Preserve the 0x100-byte TLS IPC command zone and the canonical `zero-abi` layouts.
- Keep message size, handle count, rights, and user-buffer validation fail-closed.
- Do not introduce automatic FFI translation into the kernel or HIPC hot path.
- Keep service policy and lifecycle decisions explicit through `sm`.
- Do not interpret this decision as proof of a fully isolated userspace driver architecture; DMA-capable drivers remain in Ring 0 until the Stage 9 IOMMU gate is validated.

## Implementation boundary

This ADR records the adopted architectural direction and the implementation present in the repository. It does not claim that all future HIPC extensions, user-space service isolation, or DMA migration are complete.
