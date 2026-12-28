//! Pinned compiler-produced PE32+ Console fixture for ZERO OS Stage 8c-1.
//!
//! Built from `crates/zero-pe/fixtures/stage8c_hello.rs` using `rustc`
//! (`x86_64-pc-windows-msvc`, `no_std`, no CRT) and `rust-lld` with
//! `/SUBSYSTEM:CONSOLE /NODEFAULTLIB /FIXED:NO /DYNAMICBASE /DEBUG:NONE
//! /TIMESTAMP:0`.

/// Raw bytes of the hash-locked Stage 8c-1 compiler-produced PE32+ fixture.
pub const STAGE8C_HELLO_PE: &[u8] = include_bytes!("../fixtures/stage8c_hello.exe");

/// Exact byte length of `STAGE8C_HELLO_PE`.
pub const STAGE8C_HELLO_LEN: usize = 2560;

/// Expected SHA-256 digest of `STAGE8C_HELLO_PE`.
pub const STAGE8C_HELLO_SHA256: [u8; 32] = [
    0x8d, 0xd6, 0xd2, 0xc3, 0x09, 0x5d, 0x44, 0xbf, 0xf1, 0x84, 0xd8, 0x9b, 0x2f, 0xe3, 0x85, 0x9a,
    0x40, 0x66, 0x6d, 0xfb, 0x64, 0x9b, 0x50, 0x99, 0xe1, 0xad, 0xbc, 0x70, 0x36, 0x53, 0x7a, 0x29,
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
