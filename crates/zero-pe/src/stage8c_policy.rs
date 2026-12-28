//! Stage 8c-1 PE32+ DataDirectory allowlist policy (fail-closed, `no_std`).
//!
//! Only `DIR_IMPORT` (index 1) and `DIR_BASERELOC` (index 5) may be non-empty.
//! `DIR_TLS` (index 9) and every other directory entry must be strictly empty
//! `(0, 0)`. Half-zero entries `(rva != 0, size == 0)` or `(rva == 0, size != 0)`
//! and out-of-bounds/unmapped directories are rejected.

use crate::{
    read_u32_le, DataDirectory, Pe32PlusHeader, PeError, COFF_HEADER_LEN, DATA_DIR_ENTRY_LEN,
    DATA_DIR_IMPORT_INDEX, E_LFANEW_OFFSET, PE32_PLUS_OPT_MIN_LEN, PE_SIGNATURE,
};

/// Base Relocation data directory index (`IMAGE_DIRECTORY_ENTRY_BASERELOC`).
pub const DATA_DIR_BASERELOC_INDEX: usize = 5;
/// Thread Local Storage data directory index (`IMAGE_DIRECTORY_ENTRY_TLS`).
pub const DATA_DIR_TLS_INDEX: usize = 9;
/// Minimum `NumberOfRvaAndSizes` required so TLS (index 9) can be inspected.
pub const STAGE8C_MIN_DATA_DIRS: u32 = 10;

/// Validated Stage 8c-1 data directories allowed to be present in a PE32+ image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage8cDirectories {
    pub import_dir: Option<DataDirectory>,
    pub basereloc_dir: Option<DataDirectory>,
}

/// Fail-closed validation errors for the Stage 8c-1 DataDirectory policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage8cDirectoryError {
    Parse(PeError),
    ArithmeticOverflow,
    DataDirectoryCountTooSmall {
        count: u32,
    },
    HalfZeroDirectory {
        index: usize,
        virtual_address: u32,
        size: u32,
    },
    DirectoryOutOfBounds {
        index: usize,
        virtual_address: u32,
        size: u32,
        size_of_image: u32,
    },
    DirectoryNotInAnySection {
        index: usize,
        virtual_address: u32,
        size: u32,
    },
    TlsDirectoryForbidden,
    UnsupportedDirectoryNotEmpty {
        index: usize,
        virtual_address: u32,
        size: u32,
    },
}

/// Validate all PE32+ DataDirectory entries against the Stage 8c-1 policy.
///
/// This is independent of `Pe32PlusHeader::parse` (Stage 8a) and
/// `validate_stage8b_layout` (Stage 8b) so neither earlier contract changes.
pub fn parse_stage8c_directories(buf: &[u8]) -> Result<Stage8cDirectories, Stage8cDirectoryError> {
    let header = Pe32PlusHeader::parse(buf).map_err(Stage8cDirectoryError::Parse)?;

    if header.number_of_rva_and_sizes < STAGE8C_MIN_DATA_DIRS {
        return Err(Stage8cDirectoryError::DataDirectoryCountTooSmall {
            count: header.number_of_rva_and_sizes,
        });
    }

    let e_lfanew =
        read_u32_le(buf, E_LFANEW_OFFSET).map_err(Stage8cDirectoryError::Parse)? as usize;
    let opt_off = e_lfanew
        .checked_add(PE_SIGNATURE.len())
        .and_then(|v| v.checked_add(COFF_HEADER_LEN))
        .ok_or(Stage8cDirectoryError::ArithmeticOverflow)?;
    let dir_base = opt_off
        .checked_add(PE32_PLUS_OPT_MIN_LEN)
        .ok_or(Stage8cDirectoryError::ArithmeticOverflow)?;

    let mut import_dir = None;
    let mut basereloc_dir = None;

    let count = header.number_of_rva_and_sizes as usize;
    for index in 0..count {
        let entry_off = index
            .checked_mul(DATA_DIR_ENTRY_LEN)
            .and_then(|off| dir_base.checked_add(off))
            .ok_or(Stage8cDirectoryError::ArithmeticOverflow)?;
        let size_off = entry_off
            .checked_add(4)
            .ok_or(Stage8cDirectoryError::ArithmeticOverflow)?;

        let virtual_address = read_u32_le(buf, entry_off).map_err(Stage8cDirectoryError::Parse)?;
        let size = read_u32_le(buf, size_off).map_err(Stage8cDirectoryError::Parse)?;

        if (virtual_address == 0) != (size == 0) {
            return Err(Stage8cDirectoryError::HalfZeroDirectory {
                index,
                virtual_address,
                size,
            });
        }
        if virtual_address == 0 && size == 0 {
            continue;
        }

        if index == DATA_DIR_TLS_INDEX {
            return Err(Stage8cDirectoryError::TlsDirectoryForbidden);
        }
        if index != DATA_DIR_IMPORT_INDEX && index != DATA_DIR_BASERELOC_INDEX {
            return Err(Stage8cDirectoryError::UnsupportedDirectoryNotEmpty {
                index,
                virtual_address,
                size,
            });
        }

        let dir_end = virtual_address
            .checked_add(size)
            .ok_or(Stage8cDirectoryError::ArithmeticOverflow)?;
        if dir_end > header.size_of_image {
            return Err(Stage8cDirectoryError::DirectoryOutOfBounds {
                index,
                virtual_address,
                size,
                size_of_image: header.size_of_image,
            });
        }

        let start_u64 = u64::from(virtual_address);
        let end_u64 = u64::from(dir_end);
        let mut inside_section = false;
        for sec_idx in 0..(header.number_of_sections as usize) {
            if let Some(sec) = header.section(sec_idx) {
                let (sec_start, sec_end) =
                    sec.virtual_span().map_err(Stage8cDirectoryError::Parse)?;
                if start_u64 >= sec_start && end_u64 <= sec_end {
                    inside_section = true;
                    break;
                }
            }
        }
        if !inside_section {
            return Err(Stage8cDirectoryError::DirectoryNotInAnySection {
                index,
                virtual_address,
                size,
            });
        }

        let dir = DataDirectory {
            virtual_address,
            size,
        };
        if index == DATA_DIR_IMPORT_INDEX {
            import_dir = Some(dir);
        } else {
            basereloc_dir = Some(dir);
        }
    }

    Ok(Stage8cDirectories {
        import_dir,
        basereloc_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture_8c::{STAGE8C_HELLO_LEN, STAGE8C_HELLO_PE};

    fn copy_fixture() -> [u8; STAGE8C_HELLO_LEN] {
        let mut out = [0u8; STAGE8C_HELLO_LEN];
        out.copy_from_slice(STAGE8C_HELLO_PE);
        out
    }

    fn dir_offset(buf: &[u8], index: usize) -> usize {
        let e_lfanew = read_u32_le(buf, E_LFANEW_OFFSET).unwrap() as usize;
        e_lfanew + PE_SIGNATURE.len() + COFF_HEADER_LEN + PE32_PLUS_OPT_MIN_LEN + index * 8
    }

    fn write_dir(buf: &mut [u8], index: usize, rva: u32, size: u32) {
        let off = dir_offset(buf, index);
        buf[off..off + 4].copy_from_slice(&rva.to_le_bytes());
        buf[off + 4..off + 8].copy_from_slice(&size.to_le_bytes());
    }

    #[test]
    fn allows_valid_import_and_basereloc_together() {
        let mut buf = copy_fixture();
        // Point Import directory inside existing .rdata section (va=0x2000, vsz=0x5c).
        write_dir(&mut buf, DATA_DIR_IMPORT_INDEX, 0x2000, 0x28);

        let dirs = parse_stage8c_directories(&buf).expect("import + basereloc allowed");
        assert_eq!(
            dirs.import_dir,
            Some(DataDirectory {
                virtual_address: 0x2000,
                size: 0x28,
            })
        );
        assert_eq!(
            dirs.basereloc_dir,
            Some(DataDirectory {
                virtual_address: 0x3000,
                size: 0x0c,
            })
        );
    }

    #[test]
    fn rejects_directory_count_too_small_for_tls_check() {
        let mut buf = copy_fixture();
        let e_lfanew = read_u32_le(&buf, E_LFANEW_OFFSET).unwrap() as usize;
        let opt_off = e_lfanew + PE_SIGNATURE.len() + COFF_HEADER_LEN;
        buf[opt_off + 108..opt_off + 112].copy_from_slice(&9u32.to_le_bytes());

        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::DataDirectoryCountTooSmall { count: 9 })
        );
    }

    #[test]
    fn rejects_truncated_optional_header_for_claimed_dirs() {
        let mut buf = copy_fixture();
        let e_lfanew = read_u32_le(&buf, E_LFANEW_OFFSET).unwrap() as usize;
        let opt_off = e_lfanew + PE_SIGNATURE.len() + COFF_HEADER_LEN;
        // Claim 17 dirs (112 + 17*8 = 248) while SizeOfOptionalHeader stays 240.
        buf[opt_off + 108..opt_off + 112].copy_from_slice(&17u32.to_le_bytes());

        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::Parse(
                PeError::DataDirectoryOutOfBounds
            ))
        );
    }

    #[test]
    fn rejects_half_zero_import_basereloc_and_tls() {
        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_IMPORT_INDEX, 0x2000, 0);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::HalfZeroDirectory {
                index: DATA_DIR_IMPORT_INDEX,
                virtual_address: 0x2000,
                size: 0,
            })
        );

        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_IMPORT_INDEX, 0, 0x28);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::HalfZeroDirectory {
                index: DATA_DIR_IMPORT_INDEX,
                virtual_address: 0,
                size: 0x28,
            })
        );

        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_BASERELOC_INDEX, 0x3000, 0);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::HalfZeroDirectory {
                index: DATA_DIR_BASERELOC_INDEX,
                virtual_address: 0x3000,
                size: 0,
            })
        );

        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_BASERELOC_INDEX, 0, 0x0c);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::HalfZeroDirectory {
                index: DATA_DIR_BASERELOC_INDEX,
                virtual_address: 0,
                size: 0x0c,
            })
        );

        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_TLS_INDEX, 0x2000, 0);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::HalfZeroDirectory {
                index: DATA_DIR_TLS_INDEX,
                virtual_address: 0x2000,
                size: 0,
            })
        );
    }

    #[test]
    fn rejects_non_empty_tls_and_unsupported_directories() {
        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_TLS_INDEX, 0x2000, 0x28);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::TlsDirectoryForbidden)
        );

        let mut buf = copy_fixture();
        write_dir(&mut buf, 6, 0x2000, 0x1c);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::UnsupportedDirectoryNotEmpty {
                index: 6,
                virtual_address: 0x2000,
                size: 0x1c,
            })
        );
    }

    #[test]
    fn rejects_out_of_bounds_overflow_and_unmapped_directory() {
        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_BASERELOC_INDEX, 0x3000, 0x2000);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::DirectoryOutOfBounds {
                index: DATA_DIR_BASERELOC_INDEX,
                virtual_address: 0x3000,
                size: 0x2000,
                size_of_image: 0x4000,
            })
        );

        let mut buf = copy_fixture();
        write_dir(&mut buf, DATA_DIR_BASERELOC_INDEX, 0xFFFF_FFF0, 0x20);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::ArithmeticOverflow)
        );

        let mut buf = copy_fixture();
        // Inside size_of_image (0x4000) but past .reloc end (0x3000 + 0x200 = 0x3200).
        write_dir(&mut buf, DATA_DIR_BASERELOC_INDEX, 0x3400, 0x20);
        assert_eq!(
            parse_stage8c_directories(&buf),
            Err(Stage8cDirectoryError::DirectoryNotInAnySection {
                index: DATA_DIR_BASERELOC_INDEX,
                virtual_address: 0x3400,
                size: 0x20,
            })
        );
    }
}
