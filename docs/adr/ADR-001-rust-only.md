# ADR-001: 100% Rust Core OS & UEFI Bootloader
- **Decision:** ADOPTED
- **Evidence:** ENGINEERING DESIGN
- Seluruh komponen inti ZERO OS (bootloader `uefi-rs`, microkernel `zero-kernel`, dan `sysmodules`) ditulis dalam 100% Rust tanpa kode C/C++ atau GPL di dalam tree inti.
