//! Pinned compiler-produced PE32+ Console fixture for ZERO OS Stage 8c-1.
//!
//! Built from `crates/zero-pe/fixtures/stage8c_hello.rs` on the canonical CI
//! host (`ubuntu-24.04`) using `rustc 1.101.0` (`x86_64-pc-windows-msvc`,
//! `no_std`, no CRT) and `rust-lld` with `/SUBSYSTEM:CONSOLE /NODEFAULTLIB
//! /FIXED:NO /DYNAMICBASE /DEBUG:NONE /TIMESTAMP:0`.

/// Raw bytes of the hash-locked Stage 8c-1 compiler-produced PE32+ fixture.
pub const STAGE8C_HELLO_PE: &[u8] = include_bytes!("../fixtures/stage8c_hello.exe");

/// Exact byte length of `STAGE8C_HELLO_PE`.
pub const STAGE8C_HELLO_LEN: usize = 2560;

/// Expected SHA-256 digest of `STAGE8C_HELLO_PE`.
pub const STAGE8C_HELLO_SHA256: [u8; 32] = [
    0x53, 0x25, 0x9f, 0x67, 0x40, 0xe2, 0xbc, 0x61, 0x65, 0x37, 0x0d, 0xf8, 0xbc, 0x87, 0x9c, 0x48,
    0x0e, 0x5a, 0xfd, 0x87, 0x31, 0xe5, 0x64, 0x76, 0x14, 0x67, 0xd5, 0x55, 0x91, 0x90, 0xce, 0xf7,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture_8b::sha256_bytes;
    use crate::stage8c_policy::parse_stage8c_directories;
    use crate::Pe32PlusHeader;

    #[test]
    fn stage8c_hello_fixture_matches_pinned_hash_and_profile() {
        assert_eq!(STAGE8C_HELLO_PE.len(), STAGE8C_HELLO_LEN);
        assert_eq!(sha256_bytes(STAGE8C_HELLO_PE), STAGE8C_HELLO_SHA256);

        let header = Pe32PlusHeader::parse(STAGE8C_HELLO_PE).expect("parse stage8c fixture");
        assert_eq!(header.image_base, 0x0000_0080_0000_0000);
        assert_eq!(header.section_alignment, 4096);
        assert_eq!(header.file_alignment, 512);
        assert_eq!(header.subsystem, 3);
        assert_eq!(header.number_of_rva_and_sizes, 16);

        let dirs = parse_stage8c_directories(STAGE8C_HELLO_PE).expect("stage8c dirs allowed");
        assert_eq!(dirs.import_dir, None);
        let reloc = dirs.basereloc_dir.expect("compiler emits .reloc directory");
        assert_eq!(reloc.virtual_address, 0x3000);
        assert_eq!(reloc.size, 0x0c);
    }
}
