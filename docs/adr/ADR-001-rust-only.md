# ADR-001: 100% Rust Core OS & UEFI Bootloader
- **Decision:** ADOPTED
- **Evidence:** ENGINEERING DESIGN
- Every core component of ZERO OS (`uefi-rs` bootloader, `zero-kernel` microkernel, and user-space `sysmodules`) is written in 100% Rust with zero C/C++ or GPL code in the core tree.
