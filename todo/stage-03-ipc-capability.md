# Tahap 3 — IPC & Capability
- [ ] Objek kernel *Object–Handle–Rights* (`crates/cap`, pola Horizon OS/Zircon) + *self-test* boot (menunggu CI hijau).
- [ ] IPC bergaya **HIPC** dengan zona TLS `0x100` (tanpa auto-translasi FFI di *hot path*).
- [ ] *Service Manager* (`sm`) minimal.
- [ ] Unit test validasi hak akses & batas ukuran pesan.