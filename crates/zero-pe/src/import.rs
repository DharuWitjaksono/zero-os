//! Fail-closed, `no_std` PE32+ Import Resolution and IAT writer (`DIR_IMPORT = 1`).
//!
//! Parses `IMAGE_IMPORT_DESCRIPTOR`, ILT (`OriginalFirstThunk`), and IAT
//! (`FirstThunk`), verifies NUL-terminated ASCII DLL/symbol names strictly
//! inside image bounds, rejects ordinal imports (bit 63), resolves symbols
//! exclusively through an explicit allowlist, and writes IAT slots only after
//! every descriptor and thunk passes validation (two-pass atomic).
//!
//! Callers must invoke `resolve_imports()` before sealing IAT pages `RO+NX` (`W^X`).

use crate::{read_u32_le, DataDirectory};

/// Byte length of one `IMAGE_IMPORT_DESCRIPTOR` entry.
pub const IMPORT_DESCRIPTOR_LEN: usize = 20;
/// Byte length of one PE32+ ILT/IAT thunk entry (`u64`).
pub const IMPORT_THUNK64_LEN: usize = 8;
/// Bit 63 in a PE32+ thunk entry: marks an ordinal import (forbidden in 8c-1).
pub const IMAGE_ORDINAL_FLAG64: u64 = 1u64 << 63;
/// Byte length of the `Hint` field preceding the name in `IMAGE_IMPORT_BY_NAME`.
pub const IMPORT_BY_NAME_HINT_LEN: usize = 2;
/// Defensive upper bound on a single DLL or symbol name length (bytes, excluding NUL).
pub const MAX_IMPORT_NAME_LEN: usize = 256;

/// Explicit allowlist entry mapping `(dll, symbol)` to a resolved virtual address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportAllowlistEntry<'a> {
    pub dll: &'a str,
    pub symbol: &'a str,
    pub address: u64,
}

/// Summary of validated or resolved imports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportStats {
    pub descriptors: usize,
    pub symbols_resolved: usize,
}

/// Fail-closed errors returned during import validation and IAT population.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportError {
    ArithmeticOverflow,
    DirectoryTruncated {
        size: u32,
    },
    DirectoryOutOfBounds {
        virtual_address: u32,
        size: u32,
        image_len: usize,
    },
    MissingNullDescriptor,
    MissingIlt {
        descriptor_index: usize,
    },
    MissingIat {
        descriptor_index: usize,
    },
    NameOutOfBounds {
        rva: u32,
    },
    NameMissingNullTerminator {
        rva: u32,
    },
    NameEmpty {
        rva: u32,
    },
    NameNotAscii {
        rva: u32,
    },
    ThunkOutOfBounds {
        rva: u32,
        image_len: usize,
    },
    OrdinalImportForbidden {
        descriptor_index: usize,
        thunk_index: usize,
    },
    UnknownDll {
        descriptor_index: usize,
    },
    MissingSymbol {
        descriptor_index: usize,
        thunk_index: usize,
    },
    OverlappingRegion {
        iat_rva: u32,
        other_rva: u32,
    },
}

fn ranges_overlap(
    a_start: usize,
    a_len: usize,
    b_start: usize,
    b_len: usize,
) -> Result<bool, ImportError> {
    if a_len == 0 || b_len == 0 {
        return Ok(false);
    }
    let a_end = a_start
        .checked_add(a_len)
        .ok_or(ImportError::ArithmeticOverflow)?;
    let b_end = b_start
        .checked_add(b_len)
        .ok_or(ImportError::ArithmeticOverflow)?;
    Ok(a_start < b_end && b_start < a_end)
}

fn check_range_no_overlap(
    iat_rva: usize,
    iat_len: usize,
    other_rva: usize,
    other_len: usize,
) -> Result<(), ImportError> {
    if ranges_overlap(iat_rva, iat_len, other_rva, other_len)? {
        return Err(ImportError::OverlappingRegion {
            iat_rva: iat_rva as u32,
            other_rva: other_rva as u32,
        });
    }
    Ok(())
}

struct DescriptorLayout {
    ilt_base: usize,
    ilt_len: usize,
    iat_base: usize,
    iat_len: usize,
    name_rva: usize,
    name_len: usize,
}

fn read_descriptor_layout(
    image: &[u8],
    dir_start: usize,
    desc_idx: usize,
) -> Result<DescriptorLayout, ImportError> {
    let desc_off = dir_start + desc_idx * IMPORT_DESCRIPTOR_LEN;
    let ilt_base =
        read_u32_le(image, desc_off).map_err(|_| ImportError::ArithmeticOverflow)? as usize;
    let name_rva =
        read_u32_le(image, desc_off + 12).map_err(|_| ImportError::ArithmeticOverflow)?;
    let iat_base =
        read_u32_le(image, desc_off + 16).map_err(|_| ImportError::ArithmeticOverflow)? as usize;
    let dll_name = read_cstr_ascii(image, name_rva)?;

    let mut thunk_count = 0usize;
    loop {
        let ilt_rva = ilt_base
            .checked_add(
                thunk_count
                    .checked_mul(IMPORT_THUNK64_LEN)
                    .ok_or(ImportError::ArithmeticOverflow)?,
            )
            .ok_or(ImportError::ArithmeticOverflow)?;
        if read_u64_le_at(image, ilt_rva)? == 0 {
            break;
        }
        thunk_count = thunk_count
            .checked_add(1)
            .ok_or(ImportError::ArithmeticOverflow)?;
    }

    let iat_len = thunk_count
        .checked_mul(IMPORT_THUNK64_LEN)
        .ok_or(ImportError::ArithmeticOverflow)?;
    // Includes the terminating zero ILT entry.
    let ilt_len = thunk_count
        .checked_add(1)
        .ok_or(ImportError::ArithmeticOverflow)?
        .checked_mul(IMPORT_THUNK64_LEN)
        .ok_or(ImportError::ArithmeticOverflow)?;

    Ok(DescriptorLayout {
        ilt_base,
        ilt_len,
        iat_base,
        iat_len,
        name_rva: name_rva as usize,
        name_len: dll_name.len() + 1,
    })
}

/// Ensure no written IAT range overlaps the import directory, any ILT table
/// (including its terminator), any DLL/symbol string (including Hint + NUL),
/// or any other descriptor's written IAT range.
///
/// Treats each descriptor's written IAT and ILT as contiguous byte ranges so
/// validation scales as `O(T * D + D^2)` rather than `O(T^2)` in the thunk
/// count `T` (linear in `T` for a single DLL with thousands of imports), with
/// zero heap allocation (`#![no_std]`).
fn validate_iat_non_overlapping(
    image: &[u8],
    import_dir: DataDirectory,
    descriptor_count: usize,
) -> Result<(), ImportError> {
    let dir_start = import_dir.virtual_address as usize;
    let dir_len = import_dir.size as usize;

    for write_desc_idx in 0..descriptor_count {
        let write_layout = read_descriptor_layout(image, dir_start, write_desc_idx)?;
        if write_layout.iat_len == 0 {
            continue;
        }

        // Written IAT range must not overlap the import directory itself.
        check_range_no_overlap(
            write_layout.iat_base,
            write_layout.iat_len,
            dir_start,
            dir_len,
        )?;

        // Check written IAT range against every descriptor's metadata and IAT.
        for other_desc_idx in 0..descriptor_count {
            let other_layout = if other_desc_idx == write_desc_idx {
                DescriptorLayout {
                    ilt_base: write_layout.ilt_base,
                    ilt_len: write_layout.ilt_len,
                    iat_base: write_layout.iat_base,
                    iat_len: write_layout.iat_len,
                    name_rva: write_layout.name_rva,
                    name_len: write_layout.name_len,
                }
            } else {
                read_descriptor_layout(image, dir_start, other_desc_idx)?
            };

            check_range_no_overlap(
                write_layout.iat_base,
                write_layout.iat_len,
                other_layout.name_rva,
                other_layout.name_len,
            )?;
            check_range_no_overlap(
                write_layout.iat_base,
                write_layout.iat_len,
                other_layout.ilt_base,
                other_layout.ilt_len,
            )?;
            if other_desc_idx != write_desc_idx {
                check_range_no_overlap(
                    write_layout.iat_base,
                    write_layout.iat_len,
                    other_layout.iat_base,
                    other_layout.iat_len,
                )?;
            }

            // Check every IMAGE_IMPORT_BY_NAME of `other_desc_idx` once against
            // this descriptor's contiguous written IAT range.
            let mut thunk_idx = 0usize;
            loop {
                let ilt_rva = other_layout
                    .ilt_base
                    .checked_add(
                        thunk_idx
                            .checked_mul(IMPORT_THUNK64_LEN)
                            .ok_or(ImportError::ArithmeticOverflow)?,
                    )
                    .ok_or(ImportError::ArithmeticOverflow)?;
                let ilt_entry = read_u64_le_at(image, ilt_rva)?;
                if ilt_entry == 0 {
                    break;
                }

                let hint_name_rva =
                    u32::try_from(ilt_entry).map_err(|_| ImportError::ArithmeticOverflow)?;
                let name_field_rva = hint_name_rva
                    .checked_add(IMPORT_BY_NAME_HINT_LEN as u32)
                    .ok_or(ImportError::ArithmeticOverflow)?;
                let sym_name = read_cstr_ascii(image, name_field_rva)?;
                check_range_no_overlap(
                    write_layout.iat_base,
                    write_layout.iat_len,
                    hint_name_rva as usize,
                    IMPORT_BY_NAME_HINT_LEN + sym_name.len() + 1,
                )?;

                thunk_idx = thunk_idx
                    .checked_add(1)
                    .ok_or(ImportError::ArithmeticOverflow)?;
            }
        }
    }

    Ok(())
}

fn read_u64_le_at(buf: &[u8], offset: usize) -> Result<u64, ImportError> {
    let end = offset
        .checked_add(IMPORT_THUNK64_LEN)
        .ok_or(ImportError::ArithmeticOverflow)?;
    let slice = buf.get(offset..end).ok_or(ImportError::ThunkOutOfBounds {
        rva: offset as u32,
        image_len: buf.len(),
    })?;
    let bytes: [u8; 8] = slice
        .try_into()
        .map_err(|_| ImportError::ArithmeticOverflow)?;
    Ok(u64::from_le_bytes(bytes))
}

fn read_cstr_ascii(image: &[u8], rva: u32) -> Result<&str, ImportError> {
    let start = rva as usize;
    if start >= image.len() {
        return Err(ImportError::NameOutOfBounds { rva });
    }
    let max_end = start
        .saturating_add(MAX_IMPORT_NAME_LEN + 1)
        .min(image.len());
    let window = &image[start..max_end];
    let nul_pos = window
        .iter()
        .position(|&b| b == 0)
        .ok_or(ImportError::NameMissingNullTerminator { rva })?;
    if nul_pos == 0 {
        return Err(ImportError::NameEmpty { rva });
    }
    let bytes = &window[..nul_pos];
    if !bytes.iter().all(|b| b.is_ascii() && *b >= 0x20) {
        return Err(ImportError::NameNotAscii { rva });
    }
    core::str::from_utf8(bytes).map_err(|_| ImportError::NameNotAscii { rva })
}

fn is_zero_descriptor(desc: &[u8]) -> bool {
    desc.iter().all(|&b| b == 0)
}

fn dll_matches(actual: &str, expected: &str) -> bool {
    actual.eq_ignore_ascii_case(expected)
}

fn allowlist_has_dll(allowlist: &[ImportAllowlistEntry<'_>], dll: &str) -> bool {
    allowlist.iter().any(|entry| dll_matches(dll, entry.dll))
}

fn allowlist_resolve(
    allowlist: &[ImportAllowlistEntry<'_>],
    dll: &str,
    symbol: &str,
) -> Option<u64> {
    allowlist
        .iter()
        .find(|entry| dll_matches(dll, entry.dll) && entry.symbol == symbol)
        .map(|entry| entry.address)
}

/// Validate every import descriptor, ILT/IAT bound, DLL/symbol name, and
/// allowlist match without mutating `image`.
pub fn validate_imports(
    image: &[u8],
    import_dir: DataDirectory,
    allowlist: &[ImportAllowlistEntry<'_>],
) -> Result<ImportStats, ImportError> {
    if (import_dir.size as usize) < IMPORT_DESCRIPTOR_LEN {
        return Err(ImportError::DirectoryTruncated {
            size: import_dir.size,
        });
    }
    let dir_start = import_dir.virtual_address as usize;
    let dir_end = dir_start
        .checked_add(import_dir.size as usize)
        .ok_or(ImportError::ArithmeticOverflow)?;
    if dir_end > image.len() {
        return Err(ImportError::DirectoryOutOfBounds {
            virtual_address: import_dir.virtual_address,
            size: import_dir.size,
            image_len: image.len(),
        });
    }

    let max_descriptors = (import_dir.size as usize) / IMPORT_DESCRIPTOR_LEN;
    let mut stats = ImportStats {
        descriptors: 0,
        symbols_resolved: 0,
    };
    let mut saw_null_terminator = false;

    for desc_idx in 0..max_descriptors {
        let desc_off = dir_start
            .checked_add(
                desc_idx
                    .checked_mul(IMPORT_DESCRIPTOR_LEN)
                    .ok_or(ImportError::ArithmeticOverflow)?,
            )
            .ok_or(ImportError::ArithmeticOverflow)?;
        let desc_bytes = &image[desc_off..desc_off + IMPORT_DESCRIPTOR_LEN];
        if is_zero_descriptor(desc_bytes) {
            saw_null_terminator = true;
            break;
        }

        let original_first_thunk =
            read_u32_le(image, desc_off).map_err(|_| ImportError::ArithmeticOverflow)?;
        let name_rva =
            read_u32_le(image, desc_off + 12).map_err(|_| ImportError::ArithmeticOverflow)?;
        let first_thunk =
            read_u32_le(image, desc_off + 16).map_err(|_| ImportError::ArithmeticOverflow)?;

        if original_first_thunk == 0 {
            return Err(ImportError::MissingIlt {
                descriptor_index: desc_idx,
            });
        }
        if first_thunk == 0 {
            return Err(ImportError::MissingIat {
                descriptor_index: desc_idx,
            });
        }

        let dll_name = read_cstr_ascii(image, name_rva)?;
        if !allowlist_has_dll(allowlist, dll_name) {
            return Err(ImportError::UnknownDll {
                descriptor_index: desc_idx,
            });
        }

        let mut thunk_idx = 0usize;
        loop {
            let ilt_rva = (original_first_thunk as usize)
                .checked_add(
                    thunk_idx
                        .checked_mul(IMPORT_THUNK64_LEN)
                        .ok_or(ImportError::ArithmeticOverflow)?,
                )
                .ok_or(ImportError::ArithmeticOverflow)?;
            let iat_rva = (first_thunk as usize)
                .checked_add(
                    thunk_idx
                        .checked_mul(IMPORT_THUNK64_LEN)
                        .ok_or(ImportError::ArithmeticOverflow)?,
                )
                .ok_or(ImportError::ArithmeticOverflow)?;

            let ilt_entry = read_u64_le_at(image, ilt_rva)?;
            // Verify IAT slot is also strictly within image bounds.
            let _ = read_u64_le_at(image, iat_rva)?;

            if ilt_entry == 0 {
                break;
            }
            if (ilt_entry & IMAGE_ORDINAL_FLAG64) != 0 {
                return Err(ImportError::OrdinalImportForbidden {
                    descriptor_index: desc_idx,
                    thunk_index: thunk_idx,
                });
            }

            let hint_name_rva =
                u32::try_from(ilt_entry).map_err(|_| ImportError::ArithmeticOverflow)?;
            let name_field_rva = hint_name_rva
                .checked_add(IMPORT_BY_NAME_HINT_LEN as u32)
                .ok_or(ImportError::ArithmeticOverflow)?;
            let symbol_name = read_cstr_ascii(image, name_field_rva)?;
            if allowlist_resolve(allowlist, dll_name, symbol_name).is_none() {
                return Err(ImportError::MissingSymbol {
                    descriptor_index: desc_idx,
                    thunk_index: thunk_idx,
                });
            }

            stats.symbols_resolved += 1;
            thunk_idx = thunk_idx
                .checked_add(1)
                .ok_or(ImportError::ArithmeticOverflow)?;
        }

        stats.descriptors += 1;
    }

    if !saw_null_terminator {
        return Err(ImportError::MissingNullDescriptor);
    }

    validate_iat_non_overlapping(image, import_dir, stats.descriptors)?;

    Ok(stats)
}

/// Validate all imports and populate the IAT in-place (two-pass atomic).
///
/// Must be called before sealing the IAT pages as `RO+NX` (`W^X`). If any
/// descriptor, name, ordinal check, or allowlist lookup fails, `image` is
/// left completely untouched.
pub fn resolve_imports(
    image: &mut [u8],
    import_dir: DataDirectory,
    allowlist: &[ImportAllowlistEntry<'_>],
) -> Result<ImportStats, ImportError> {
    let stats = validate_imports(image, import_dir, allowlist)?;
    let dir_start = import_dir.virtual_address as usize;

    for desc_idx in 0..stats.descriptors {
        let desc_off = dir_start + desc_idx * IMPORT_DESCRIPTOR_LEN;
        let original_first_thunk =
            read_u32_le(image, desc_off).map_err(|_| ImportError::ArithmeticOverflow)? as usize;
        let name_rva =
            read_u32_le(image, desc_off + 12).map_err(|_| ImportError::ArithmeticOverflow)?;
        let first_thunk = read_u32_le(image, desc_off + 16)
            .map_err(|_| ImportError::ArithmeticOverflow)? as usize;

        let mut thunk_idx = 0usize;
        loop {
            let ilt_rva = original_first_thunk + thunk_idx * IMPORT_THUNK64_LEN;
            let iat_rva = first_thunk + thunk_idx * IMPORT_THUNK64_LEN;
            let ilt_entry = read_u64_le_at(image, ilt_rva)?;
            if ilt_entry == 0 {
                break;
            }
            let name_field_rva = (ilt_entry as u32) + (IMPORT_BY_NAME_HINT_LEN as u32);
            let resolved_addr = {
                let dll_name = read_cstr_ascii(image, name_rva)?;
                let symbol_name = read_cstr_ascii(image, name_field_rva)?;
                allowlist_resolve(allowlist, dll_name, symbol_name).ok_or(
                    ImportError::MissingSymbol {
                        descriptor_index: desc_idx,
                        thunk_index: thunk_idx,
                    },
                )?
            };
            image[iat_rva..iat_rva + IMPORT_THUNK64_LEN]
                .copy_from_slice(&resolved_addr.to_le_bytes());
            thunk_idx += 1;
        }
    }

    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_ALLOWLIST: &[ImportAllowlistEntry<'static>] = &[
        ImportAllowlistEntry {
            dll: "kernel32.dll",
            symbol: "WriteFile",
            address: 0x0000_7FFF_0001_0010,
        },
        ImportAllowlistEntry {
            dll: "kernel32.dll",
            symbol: "ExitProcess",
            address: 0x0000_7FFF_0001_0020,
        },
    ];

    fn write_u32(buf: &mut [u8], off: usize, v: u32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn write_u64(buf: &mut [u8], off: usize, v: u64) {
        buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    fn write_bytes(buf: &mut [u8], off: usize, bytes: &[u8]) {
        buf[off..off + bytes.len()].copy_from_slice(bytes);
    }

    /// Build a minimal valid PE32+ import layout inside a 0x400-byte image slice.
    fn build_valid_import_image() -> ([u8; 0x400], DataDirectory) {
        let mut img = [0u8; 0x400];
        // Descriptor 0 at 0x100 (null descriptor follows at 0x114).
        write_u32(&mut img, 0x100, 0x180); // OriginalFirstThunk (ILT)
        write_u32(&mut img, 0x10C, 0x200); // Name ("KERNEL32.DLL\0")
        write_u32(&mut img, 0x110, 0x1C0); // FirstThunk (IAT)

        // ILT at 0x180: two hint/name RVAs + null terminator.
        write_u64(&mut img, 0x180, 0x220);
        write_u64(&mut img, 0x188, 0x240);
        write_u64(&mut img, 0x190, 0);

        // IAT at 0x1C0: placeholders overwritten by resolve_imports.
        write_u64(&mut img, 0x1C0, 0x220);
        write_u64(&mut img, 0x1C8, 0x240);
        write_u64(&mut img, 0x1D0, 0);

        // Strings.
        write_bytes(&mut img, 0x200, b"KERNEL32.DLL\0");
        write_bytes(&mut img, 0x222, b"WriteFile\0");
        write_bytes(&mut img, 0x242, b"ExitProcess\0");

        let dir = DataDirectory {
            virtual_address: 0x100,
            size: 40, // 1 descriptor + 1 null descriptor
        };
        (img, dir)
    }

    #[test]
    fn resolves_allowlisted_imports_case_insensitively_for_dll() {
        let (mut img, dir) = build_valid_import_image();
        let stats = resolve_imports(&mut img, dir, TEST_ALLOWLIST).expect("resolve succeeds");
        assert_eq!(
            stats,
            ImportStats {
                descriptors: 1,
                symbols_resolved: 2,
            }
        );
        assert_eq!(
            u64::from_le_bytes(img[0x1C0..0x1C8].try_into().unwrap()),
            0x0000_7FFF_0001_0010
        );
        assert_eq!(
            u64::from_le_bytes(img[0x1C8..0x1D0].try_into().unwrap()),
            0x0000_7FFF_0001_0020
        );
        assert_eq!(u64::from_le_bytes(img[0x1D0..0x1D8].try_into().unwrap()), 0);
    }

    #[test]
    fn rejects_missing_symbol_and_leaves_iat_untouched() {
        let (mut img, dir) = build_valid_import_image();
        write_bytes(&mut img, 0x242, b"NoSuchFn\0\0\0\0");
        let original_iat0 = u64::from_le_bytes(img[0x1C0..0x1C8].try_into().unwrap());

        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::MissingSymbol {
                descriptor_index: 0,
                thunk_index: 1,
            })
        );
        assert_eq!(
            u64::from_le_bytes(img[0x1C0..0x1C8].try_into().unwrap()),
            original_iat0
        );
    }

    #[test]
    fn rejects_unknown_dll() {
        let (mut img, dir) = build_valid_import_image();
        write_bytes(&mut img, 0x200, b"EVIL.DLL\0\0\0\0\0");
        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::UnknownDll {
                descriptor_index: 0,
            })
        );
    }

    #[test]
    fn rejects_ordinal_import() {
        let (mut img, dir) = build_valid_import_image();
        write_u64(&mut img, 0x180, IMAGE_ORDINAL_FLAG64 | 42);
        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::OrdinalImportForbidden {
                descriptor_index: 0,
                thunk_index: 0,
            })
        );
    }

    #[test]
    fn rejects_truncated_directory_and_missing_null_descriptor() {
        let (mut img, _) = build_valid_import_image();
        let small = DataDirectory {
            virtual_address: 0x100,
            size: 16,
        };
        assert_eq!(
            resolve_imports(&mut img, small, TEST_ALLOWLIST),
            Err(ImportError::DirectoryTruncated { size: 16 })
        );

        let no_null = DataDirectory {
            virtual_address: 0x100,
            size: 20,
        };
        assert_eq!(
            resolve_imports(&mut img, no_null, TEST_ALLOWLIST),
            Err(ImportError::MissingNullDescriptor)
        );
    }

    #[test]
    fn rejects_missing_ilt_missing_iat_and_unterminated_name() {
        let (mut img, dir) = build_valid_import_image();
        write_u32(&mut img, 0x100, 0);
        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::MissingIlt {
                descriptor_index: 0,
            })
        );

        let (mut img, dir) = build_valid_import_image();
        write_u32(&mut img, 0x110, 0);
        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::MissingIat {
                descriptor_index: 0,
            })
        );

        let (mut img, dir) = build_valid_import_image();
        // Fill from 0x200 to end with non-NUL ASCII so DLL name never terminates.
        for byte in &mut img[0x200..] {
            *byte = b'A';
        }
        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::NameMissingNullTerminator { rva: 0x200 })
        );
    }

    #[test]
    fn rejects_iat_overlapping_import_directory_and_leaves_image_unchanged() {
        let (mut img, dir) = build_valid_import_image();
        // Point IAT into the import directory at 0x120 (within [0x100, 0x128)).
        write_u32(&mut img, 0x110, 0x120);
        let snapshot = img;

        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::OverlappingRegion {
                iat_rva: 0x120,
                other_rva: 0x100,
            })
        );
        assert_eq!(img, snapshot);
    }

    #[test]
    fn rejects_iat_overlapping_ilt_and_leaves_image_unchanged() {
        let (mut img, dir) = build_valid_import_image();
        // Point IAT to partially overlap ILT slot 0 ([0x180, 0x188)).
        write_u32(&mut img, 0x110, 0x184);
        let snapshot = img;

        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::OverlappingRegion {
                iat_rva: 0x184,
                other_rva: 0x180,
            })
        );
        assert_eq!(img, snapshot);
    }

    #[test]
    fn rejects_iat_overlapping_dll_or_symbol_name() {
        let (mut img, dir) = build_valid_import_image();
        // Point IAT to overlap DLL name "KERNEL32.DLL\0" at 0x200.
        write_u32(&mut img, 0x110, 0x208);
        let snapshot = img;
        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::OverlappingRegion {
                iat_rva: 0x208,
                other_rva: 0x200,
            })
        );
        assert_eq!(img, snapshot);

        let (mut img, dir) = build_valid_import_image();
        // Point IAT to overlap IMAGE_IMPORT_BY_NAME for "WriteFile\0" at 0x220.
        write_u32(&mut img, 0x110, 0x224);
        let snapshot = img;
        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::OverlappingRegion {
                iat_rva: 0x224,
                other_rva: 0x220,
            })
        );
        assert_eq!(img, snapshot);
    }

    #[test]
    fn rejects_overlapping_iat_slots_across_descriptors() {
        let mut img = [0u8; 0x400];
        // Descriptor 0 at 0x100
        write_u32(&mut img, 0x100, 0x180); // ILT0
        write_u32(&mut img, 0x10C, 0x200); // DLL0
        write_u32(&mut img, 0x110, 0x1C0); // IAT0
                                           // Descriptor 1 at 0x114
        write_u32(&mut img, 0x114, 0x198); // ILT1
        write_u32(&mut img, 0x120, 0x200); // DLL1 (shared read-only string is allowed)
        write_u32(&mut img, 0x124, 0x1C4); // IAT1 overlaps IAT0 [0x1C0, 0x1C8)

        write_u64(&mut img, 0x180, 0x220);
        write_u64(&mut img, 0x188, 0);
        write_u64(&mut img, 0x198, 0x240);
        write_u64(&mut img, 0x1A0, 0);
        write_bytes(&mut img, 0x200, b"KERNEL32.DLL\0");
        write_bytes(&mut img, 0x222, b"WriteFile\0");
        write_bytes(&mut img, 0x242, b"ExitProcess\0");

        let dir = DataDirectory {
            virtual_address: 0x100,
            size: 60, // 2 descriptors + 1 null descriptor
        };
        let snapshot = img;

        assert_eq!(
            resolve_imports(&mut img, dir, TEST_ALLOWLIST),
            Err(ImportError::OverlappingRegion {
                iat_rva: 0x1C0,
                other_rva: 0x1C4,
            })
        );
        assert_eq!(img, snapshot);
    }

    #[test]
    fn allows_adjacent_non_overlapping_iat_and_ilt() {
        let (mut img, dir) = build_valid_import_image();
        // ILT occupies [0x180, 0x198); place IAT immediately adjacent at 0x198.
        write_u32(&mut img, 0x110, 0x198);
        write_u64(&mut img, 0x198, 0x220);
        write_u64(&mut img, 0x1A0, 0x240);
        write_u64(&mut img, 0x1A8, 0);

        let stats = resolve_imports(&mut img, dir, TEST_ALLOWLIST).expect("adjacent allowed");
        assert_eq!(
            stats,
            ImportStats {
                descriptors: 1,
                symbols_resolved: 2,
            }
        );
        assert_eq!(
            u64::from_le_bytes(img[0x198..0x1A0].try_into().unwrap()),
            0x0000_7FFF_0001_0010
        );
        assert_eq!(
            u64::from_le_bytes(img[0x1A0..0x1A8].try_into().unwrap()),
            0x0000_7FFF_0001_0020
        );
    }

    #[test]
    fn validates_large_import_table_without_quadratic_rescan() {
        extern crate std;
        const COUNT: usize = 10_000;
        let dir_rva = 0x100usize;
        let dll_rva = 0x140usize;
        let sym_rva = 0x160usize;
        let ilt_rva = 0x200usize;
        let table_bytes = (COUNT + 1) * IMPORT_THUNK64_LEN;
        let iat_rva = ilt_rva + table_bytes;
        let image_len = iat_rva + table_bytes;

        let mut img = std::vec![0u8; image_len];
        // Descriptor 0 + null terminator descriptor.
        write_u32(&mut img, dir_rva, ilt_rva as u32);
        write_u32(&mut img, dir_rva + 12, dll_rva as u32);
        write_u32(&mut img, dir_rva + 16, iat_rva as u32);
        write_bytes(&mut img, dll_rva, b"KERNEL32.DLL\0");
        write_bytes(&mut img, sym_rva + IMPORT_BY_NAME_HINT_LEN, b"WriteFile\0");

        for i in 0..COUNT {
            let off = i * IMPORT_THUNK64_LEN;
            write_u64(&mut img, ilt_rva + off, sym_rva as u64);
            write_u64(&mut img, iat_rva + off, sym_rva as u64);
        }

        let dir = DataDirectory {
            virtual_address: dir_rva as u32,
            size: (2 * IMPORT_DESCRIPTOR_LEN) as u32,
        };
        let stats = resolve_imports(&mut img, dir, TEST_ALLOWLIST).expect("large table resolves");
        assert_eq!(
            stats,
            ImportStats {
                descriptors: 1,
                symbols_resolved: COUNT,
            }
        );
        assert_eq!(
            u64::from_le_bytes(img[iat_rva..iat_rva + 8].try_into().unwrap()),
            0x0000_7FFF_0001_0010
        );
        let last_off = iat_rva + (COUNT - 1) * IMPORT_THUNK64_LEN;
        assert_eq!(
            u64::from_le_bytes(img[last_off..last_off + 8].try_into().unwrap()),
            0x0000_7FFF_0001_0010
        );
        let term_off = iat_rva + COUNT * IMPORT_THUNK64_LEN;
        assert_eq!(
            u64::from_le_bytes(img[term_off..term_off + 8].try_into().unwrap()),
            0
        );
    }
}
