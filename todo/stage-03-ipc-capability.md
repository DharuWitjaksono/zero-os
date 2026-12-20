# Stage 3 — IPC & Capability
- [x] Object–Handle–Rights kernel objects (`crates/cap`, Horizon OS/Zircon model) + boot self-test (CI run `50609239145`, commit `108e961`).
- [x] HIPC-style IPC (`crates/hipc`) with `0x100` TLS command zone (no FFI auto-translation on the hot path) + boot self-test (CI run `50610074187`, commit `64eb2f7`).
- [x] Minimal Service Manager (`sm`) (`crates/sm` + boot self-test, CI run `50611060540`, commit `34df90e`).
- [x] Unit tests for rights attenuation and message size bounds (`cap`: 3, `hipc`: 3, `sm`: 3 — CI run `50611060540`, commit `34df90e`).
