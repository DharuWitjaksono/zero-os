# Tahap 3 — IPC & Capability
- [x] Objek kernel *Object–Handle–Rights* (`crates/cap`, pola Horizon OS/Zircon) + *self-test* boot (CI run `50609239145`).
- [ ] IPC bergaya **HIPC** (`crates/hipc`) dengan zona TLS `0x100` (tanpa auto-translasi FFI di *hot path*) + *self-test* boot (menunggu CI hijau).
- [ ] *Service Manager* (`sm`) minimal.
- [ ] Unit test validasi hak akses & batas ukuran pesan.