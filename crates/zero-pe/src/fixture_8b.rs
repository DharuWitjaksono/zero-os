//! Deterministic clean-room synthetic PE32+ fixture builder for Stage 8b-3.
//!
//! Provenance (`docs/stage-08b-pe-loader-spec.md`):
//! - Generator source: `crates/zero-pe/src/fixture_8b.rs::build_stage8b_fixture()`
//!   (pure `#![no_std]`, zero external dependencies, `#![forbid(unsafe_code)]`,
//!   authored clean-room inside this repository under the repository license).
//! - Verification / regeneration command: `cargo test --locked -p zero-pe fixture_8b`
//! - Pinned SHA-256 digest:
//!   `49176b71a07688ea286dbf4cfcca173f40955376dcffdc597f596d109c118c84`
//!
//! Produces a single fixed-base `x86_64` Console image with no imports,
//! no relocations, and no TLS, covering all three permitted W^X page kinds:
//! - `.text`  (`RX`):    minimal clean-room stub `mov eax, 4; syscall; ud2`
//! - `.rdata` (`RO+NX`): 4-byte marker `b"ZPE8"`
//! - `.data`  (`RW+NX`): pure BSS (`SizeOfRawData = 0`, `VirtualSize = 0x100`)

use crate::{
    IMAGE_FILE_MACHINE_AMD64, IMAGE_SCN_MEM_EXECUTE, IMAGE_SCN_MEM_READ, IMAGE_SCN_MEM_WRITE,
    IMAGE_SUBSYSTEM_WINDOWS_CUI, PE32_PLUS_MAGIC,
};

pub const STAGE8B_IMAGE_BASE: u64 = 0x0000_0080_0001_0000;
pub const STAGE8B_FIXTURE_LEN: usize = 0x600;
pub const STAGE8B_SIZE_OF_HEADERS: u32 = 0x200;
pub const STAGE8B_SIZE_OF_IMAGE: u32 = 0x4000;
pub const STAGE8B_ENTRY_POINT_RVA: u32 = 0x1000;
pub const STAGE8B_ENTRY_POINT_VA: u64 = STAGE8B_IMAGE_BASE + STAGE8B_ENTRY_POINT_RVA as u64;

/// Clean-room x86-64 exit stub:
/// `b8 04 00 00 00` = `mov eax, 4` (`SyscallNumber::Exit = 4`, zero-extends to `RAX`)
/// `0f 05`          = `syscall`
/// `0f 0b`          = `ud2` (fails closed if syscall unexpectedly returns)
pub const STAGE8B_EXIT_STUB: [u8; 9] = [0xB8, 0x04, 0x00, 0x00, 0x00, 0x0F, 0x05, 0x0F, 0x0B];

const LFANEW: usize = 0x40;
const COFF_OFFSET: usize = LFANEW + 4;
const OPT_OFFSET: usize = COFF_OFFSET + 20;
const OPT_SIZE: usize = 112 + 16 * 8; // 240 bytes
const SEC_TABLE_OFFSET: usize = OPT_OFFSET + OPT_SIZE; // 0x148 (3 * 40 = 120 -> ends 0x1C0 <= 0x200)

const fn put_u16(
    mut b: [u8; STAGE8B_FIXTURE_LEN],
    off: usize,
    v: u16,
) -> [u8; STAGE8B_FIXTURE_LEN] {
    let e = v.to_le_bytes();
    b[off] = e[0];
    b[off + 1] = e[1];
    b
}

const fn put_u32(
    mut b: [u8; STAGE8B_FIXTURE_LEN],
    off: usize,
    v: u32,
) -> [u8; STAGE8B_FIXTURE_LEN] {
    let e = v.to_le_bytes();
    b[off] = e[0];
    b[off + 1] = e[1];
    b[off + 2] = e[2];
    b[off + 3] = e[3];
    b
}

const fn put_u64(
    mut b: [u8; STAGE8B_FIXTURE_LEN],
    off: usize,
    v: u64,
) -> [u8; STAGE8B_FIXTURE_LEN] {
    let e = v.to_le_bytes();
    let mut i = 0;
    while i < 8 {
        b[off + i] = e[i];
        i += 1;
    }
    b
}

const fn put_bytes<const N: usize>(
    mut b: [u8; STAGE8B_FIXTURE_LEN],
    off: usize,
    src: [u8; N],
) -> [u8; STAGE8B_FIXTURE_LEN] {
    let mut i = 0;
    while i < N {
        b[off + i] = src[i];
        i += 1;
    }
    b
}

/// Build the deterministic Stage 8b-3 synthetic PE32+ image.
pub const fn build_stage8b_fixture() -> [u8; STAGE8B_FIXTURE_LEN] {
    let mut b = [0u8; STAGE8B_FIXTURE_LEN];

    // DOS header
    b[0] = b'M';
    b[1] = b'Z';
    b = put_u32(b, 0x3C, LFANEW as u32);

    // PE signature
    b[LFANEW] = b'P';
    b[LFANEW + 1] = b'E';

    // COFF header
    b = put_u16(b, COFF_OFFSET, IMAGE_FILE_MACHINE_AMD64);
    b = put_u16(b, COFF_OFFSET + 2, 3); // NumberOfSections
    b = put_u16(b, COFF_OFFSET + 16, OPT_SIZE as u16);
    b = put_u16(b, COFF_OFFSET + 18, 0x0022); // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE

    // Optional header (PE32+)
    b = put_u16(b, OPT_OFFSET, PE32_PLUS_MAGIC);
    b = put_u32(b, OPT_OFFSET + 16, STAGE8B_ENTRY_POINT_RVA);
    b = put_u64(b, OPT_OFFSET + 24, STAGE8B_IMAGE_BASE);
    b = put_u32(b, OPT_OFFSET + 32, 0x1000); // SectionAlignment
    b = put_u32(b, OPT_OFFSET + 36, 0x200); // FileAlignment
    b = put_u32(b, OPT_OFFSET + 56, STAGE8B_SIZE_OF_IMAGE);
    b = put_u32(b, OPT_OFFSET + 60, STAGE8B_SIZE_OF_HEADERS);
    b = put_u16(b, OPT_OFFSET + 68, IMAGE_SUBSYSTEM_WINDOWS_CUI);
    b = put_u32(b, OPT_OFFSET + 108, 16); // NumberOfRvaAndSizes (all dirs zero)

    // Section 0: .text (RX) — VA 0x1000, Raw 0x200, VirtualSize 9, RawSize 0x200
    let s0 = SEC_TABLE_OFFSET;
    b = put_bytes(b, s0, *b".text\0\0\0");
    b = put_u32(b, s0 + 8, STAGE8B_EXIT_STUB.len() as u32);
    b = put_u32(b, s0 + 12, 0x1000);
    b = put_u32(b, s0 + 16, 0x200);
    b = put_u32(b, s0 + 20, 0x200);
    b = put_u32(b, s0 + 36, IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE);

    // Section 1: .rdata (RO+NX) — VA 0x2000, Raw 0x400, VirtualSize 4, RawSize 0x200
    let s1 = SEC_TABLE_OFFSET + 40;
    b = put_bytes(b, s1, *b".rdata\0\0");
    b = put_u32(b, s1 + 8, 4);
    b = put_u32(b, s1 + 12, 0x2000);
    b = put_u32(b, s1 + 16, 0x200);
    b = put_u32(b, s1 + 20, 0x400);
    b = put_u32(b, s1 + 36, IMAGE_SCN_MEM_READ);

    // Section 2: .data (RW+NX, pure BSS) — VA 0x3000, Raw 0, VirtualSize 0x100, RawSize 0
    let s2 = SEC_TABLE_OFFSET + 80;
    b = put_bytes(b, s2, *b".data\0\0\0");
    b = put_u32(b, s2 + 8, 0x100);
    b = put_u32(b, s2 + 12, 0x3000);
    b = put_u32(b, s2 + 16, 0);
    b = put_u32(b, s2 + 20, 0);
    b = put_u32(b, s2 + 36, IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE);

    // Section payloads
    b = put_bytes(b, 0x200, STAGE8B_EXIT_STUB);
    b = put_bytes(b, 0x400, *b"ZPE8");

    b
}

/// Pure `#![no_std]` SHA-256 digest used for Stage 8b-3 fixture provenance verification.
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let total_blocks = (data.len() + 9).div_ceil(64);

    let mut blk_idx = 0usize;
    while blk_idx < total_blocks {
        let mut block = [0u8; 64];
        let base = blk_idx * 64;
        let mut i = 0usize;
        while i < 64 {
            let pos = base + i;
            if pos < data.len() {
                block[i] = data[pos];
            } else if pos == data.len() {
                block[i] = 0x80;
            }
            i += 1;
        }
        if blk_idx + 1 == total_blocks {
            let len_bytes = bit_len.to_be_bytes();
            let mut j = 0usize;
            while j < 8 {
                block[56 + j] = len_bytes[j];
                j += 1;
            }
        }

        let mut w = [0u32; 64];
        let mut t = 0usize;
        while t < 16 {
            let o = t * 4;
            w[t] = u32::from_be_bytes([block[o], block[o + 1], block[o + 2], block[o + 3]]);
            t += 1;
        }
        while t < 64 {
            let s0 = w[t - 15].rotate_right(7) ^ w[t - 15].rotate_right(18) ^ (w[t - 15] >> 3);
            let s1 = w[t - 2].rotate_right(17) ^ w[t - 2].rotate_right(19) ^ (w[t - 2] >> 10);
            w[t] = w[t - 16]
                .wrapping_add(s0)
                .wrapping_add(w[t - 7])
                .wrapping_add(s1);
            t += 1;
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        let mut r = 0usize;
        while r < 64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[r])
                .wrapping_add(w[r]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
            r += 1;
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);

        blk_idx += 1;
    }

    let mut out = [0u8; 32];
    let mut k = 0usize;
    while k < 8 {
        let bytes = h[k].to_be_bytes();
        out[k * 4] = bytes[0];
        out[k * 4 + 1] = bytes[1];
        out[k * 4 + 2] = bytes[2];
        out[k * 4 + 3] = bytes[3];
        k += 1;
    }
    out
}

/// Pinned SHA-256 digest of `build_stage8b_fixture()`:
/// `49176b71a07688ea286dbf4cfcca173f40955376dcffdc597f596d109c118c84`
/// Update ONLY via a reviewed fixture/provenance change.
pub const STAGE8B_FIXTURE_SHA256: [u8; 32] = [
    0x49, 0x17, 0x6b, 0x71, 0xa0, 0x76, 0x88, 0xea, 0x28, 0x6d, 0xbf, 0x4c, 0xfc, 0xca, 0x17, 0x3f,
    0x40, 0x95, 0x53, 0x76, 0xdc, 0xff, 0xdc, 0x59, 0x7f, 0x59, 0x6d, 0x10, 0x9c, 0x11, 0x8c, 0x84,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MappingPlan, PagePermissions, PageSource};

    #[test]
    fn stage8b_fixture_plans_cleanly_and_covers_all_wx_kinds() {
        let bytes = build_stage8b_fixture();
        let plan = MappingPlan::build(&bytes).expect("fixture must pass Stage 8b-1/8b-2");
        assert_eq!(plan.image_base(), STAGE8B_IMAGE_BASE);
        assert_eq!(plan.entry_point_va(), STAGE8B_ENTRY_POINT_VA);
        assert_eq!(plan.section_count(), 3);

        let mut pages = plan.pages();
        let p0 = pages.next().expect(".text page");
        assert_eq!(p0.va, STAGE8B_IMAGE_BASE + 0x1000);
        assert_eq!(p0.permissions, PagePermissions::Rx);
        assert_eq!(
            p0.source,
            PageSource::RawCopy {
                offset: 0x200,
                len: 9
            }
        );

        let p1 = pages.next().expect(".rdata page");
        assert_eq!(p1.va, STAGE8B_IMAGE_BASE + 0x2000);
        assert_eq!(p1.permissions, PagePermissions::RoNx);
        assert_eq!(
            p1.source,
            PageSource::RawCopy {
                offset: 0x400,
                len: 4
            }
        );

        let p2 = pages.next().expect(".data BSS page");
        assert_eq!(p2.va, STAGE8B_IMAGE_BASE + 0x3000);
        assert_eq!(p2.permissions, PagePermissions::RwNx);
        assert_eq!(p2.source, PageSource::ZeroFill);

        assert_eq!(pages.next(), None);
    }

    #[test]
    fn stage8b_fixture_sha256_known_vector_and_pin() {
        assert_eq!(
            sha256_bytes(b""),
            [
                0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
                0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
                0x78, 0x52, 0xb8, 0x55,
            ]
        );
        let digest = sha256_bytes(&build_stage8b_fixture());
        assert_eq!(digest, STAGE8B_FIXTURE_SHA256, "got {:02x?}", digest);
    }
}
