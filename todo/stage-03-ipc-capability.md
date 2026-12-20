# Tahap 3 — IPC & Capability
- [x] Objek kernel *Object–Handle–Rights* (`crates/cap`, pola Horizon OS/Zircon) + *self-test* boot (CI run `50609239145`, commit `108e961`).
- [x] IPC bergaya **HIPC** (`crates/hipc`) dengan zona TLS `0x100` (tanpa auto-translasi FFI di *hot path*) + *self-test* boot (CI run `50610074187`, commit `64eb2f7`).
- [x] *Service Manager* (`sm`) minimal (`crates/sm` + *self-test* boot, CI run `50611060540`, commit `34df90e`).
- [x] Unit test validasi hak akses & batas ukuran pesan (`cap`: 3, `hipc`: 3, `sm`: 3 — CI run `50611060540`, commit `34df90e`).
