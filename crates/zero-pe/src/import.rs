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
}
