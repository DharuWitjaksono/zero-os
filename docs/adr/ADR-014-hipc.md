# ADR-014: HIPC-Style IPC & Service Manager
- **Decision:** ADOPTED (Ring 0 foundation validated; user-space migration & lifecycle pending Stage 7a)
- **Evidence:** STAGE 3 CI-VALIDATED (`crates/hipc`, `crates/sm`, run `50611060540`)
- Lightweight IPC protocol built on a fixed `0x100` TLS command buffer and zero-copy bulk `shm` VMO path, brokered by the Service Manager (`sm`). Currently validated as a minimal Ring 0 registry; moving `sm` to Ring 3 with manifest/heartbeat/revocation/respawn is scoped to Stage 7a.
