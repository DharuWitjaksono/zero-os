//! Fail-closed, `no_std` PE32+ Base Relocation parser and applier (`DIR_BASERELOC = 5`).
//!
//! Supports only `IMAGE_REL_BASED_ABSOLUTE` (0, padding no-op) and
//! `IMAGE_REL_BASED_DIR64` (10, 64-bit signed delta fixup). Validation runs
//! completely before any byte in the target image is mutated so a malformed
//! later entry cannot leave a partially relocated image.

use crate::{read_u16_le, read_u32_le};

/// Padding / no-op relocation entry type (`IMAGE_REL_BASED_ABSOLUTE`).
pub const IMAGE_REL_BASED_ABSOLUTE: u16 = 0;
/// 64-bit address relocation entry type (`IMAGE_REL_BASED_DIR64`).
pub const IMAGE_REL_BASED_DIR64: u16 = 10;
/// Size of `IMAGE_BASE_RELOCATION` header (`VirtualAddress` + `SizeOfBlock`).
pub const RELOC_BLOCK_HEADER_LEN: usize = 8;
/// Size of a single relocation type/offset entry (`u16`).
pub const RELOC_ENTRY_LEN: usize = 2;
/// Byte width of a `DIR64` fixup target (`u64`).
pub const RELOC_DIR64_WIDTH: usize = 8;

/// Summary of validated or applied base relocation entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelocStats {
    pub blocks: usize,
    pub dir64_applied: usize,
    pub absolute_skipped: usize,
}

/// Fail-closed errors returned when validating or applying base relocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocError {
    ArithmeticOverflow,
    InvalidBlockSize {
        block_offset: usize,
        size_of_block: u32,
    },
    OddBlockSize {
        block_offset: usize,
        size_of_block: u32,
    },
    BlockTruncated {
        block_offset: usize,
        size_of_block: usize,
        remaining: usize,
    },
    UnsupportedRelocType {
        page_rva: u32,
        entry_offset: u16,
        reloc_type: u16,
    },
    TargetOverflow {
        page_rva: u32,
        entry_offset: u16,
    },
    TargetOutOfBounds {
        target_rva: u32,
        image_len: usize,
    },
    ValueOverflow {
        target_rva: u32,
        value: u64,
        delta: i128,
    },
    OverlappingTarget {
        first_target_rva: u32,
        second_target_rva: u32,
    },
}

fn find_overlapping_dir64_target(
    reloc_bytes: &[u8],
    current_block_offset: usize,
    current_entry_pos: usize,
    candidate_rva: u32,
) -> Result<Option<u32>, RelocError> {
    let candidate_start = u64::from(candidate_rva);
    let candidate_end = candidate_start + RELOC_DIR64_WIDTH as u64;

    let mut prev_block_offset = 0usize;
    while prev_block_offset <= current_block_offset {
        let prev_page_rva = read_u32_le(reloc_bytes, prev_block_offset).map_err(|_| {
            RelocError::BlockTruncated {
                block_offset: prev_block_offset,
                size_of_block: RELOC_BLOCK_HEADER_LEN,
                remaining: reloc_bytes.len() - prev_block_offset,
            }
        })?;
        let prev_size_of_block = read_u32_le(reloc_bytes, prev_block_offset + 4).map_err(|_| {
            RelocError::BlockTruncated {
                block_offset: prev_block_offset,
                size_of_block: RELOC_BLOCK_HEADER_LEN,
                remaining: reloc_bytes.len() - prev_block_offset,
            }
        })? as usize;

        let prev_entries_start = prev_block_offset
            .checked_add(RELOC_BLOCK_HEADER_LEN)
            .ok_or(RelocError::ArithmeticOverflow)?;
        let prev_entries_end = if prev_block_offset == current_block_offset {
            current_entry_pos
        } else {
            prev_block_offset
                .checked_add(prev_size_of_block)
                .ok_or(RelocError::ArithmeticOverflow)?
        };

        let mut prev_entry_pos = prev_entries_start;
        while prev_entry_pos < prev_entries_end {
            let prev_entry = read_u16_le(reloc_bytes, prev_entry_pos)
                .map_err(|_| RelocError::ArithmeticOverflow)?;
            if (prev_entry >> 12) == IMAGE_REL_BASED_DIR64 {
                let prev_offset = prev_entry & 0x0FFF;
                let prev_rva = prev_page_rva.checked_add(u32::from(prev_offset)).ok_or(
                    RelocError::TargetOverflow {
                        page_rva: prev_page_rva,
                        entry_offset: prev_offset,
                    },
                )?;
                let prev_start = u64::from(prev_rva);
                let prev_end = prev_start + RELOC_DIR64_WIDTH as u64;
                if candidate_start < prev_end && prev_start < candidate_end {
                    return Ok(Some(prev_rva));
                }
            }
            prev_entry_pos = prev_entry_pos
                .checked_add(RELOC_ENTRY_LEN)
                .ok_or(RelocError::ArithmeticOverflow)?;
        }

        prev_block_offset = prev_block_offset
            .checked_add(prev_size_of_block)
            .ok_or(RelocError::ArithmeticOverflow)?;
    }

    Ok(None)
}

fn read_u64_le_at(buf: &[u8], offset: usize) -> Result<u64, RelocError> {
    let end = offset
        .checked_add(RELOC_DIR64_WIDTH)
        .ok_or(RelocError::ArithmeticOverflow)?;
    let slice = buf.get(offset..end).ok_or(RelocError::ArithmeticOverflow)?;
    let bytes: [u8; 8] = slice
        .try_into()
        .map_err(|_| RelocError::ArithmeticOverflow)?;
    Ok(u64::from_le_bytes(bytes))
}

fn compute_delta(preferred_base: u64, actual_base: u64) -> i128 {
    i128::from(actual_base) - i128::from(preferred_base)
}

fn relocate_value(target_rva: u32, old_value: u64, delta: i128) -> Result<u64, RelocError> {
    let relocated = i128::from(old_value)
        .checked_add(delta)
        .ok_or(RelocError::ValueOverflow {
            target_rva,
            value: old_value,
            delta,
        })?;
    u64::try_from(relocated).map_err(|_| RelocError::ValueOverflow {
        target_rva,
        value: old_value,
        delta,
    })
}

/// Validate every base-relocation block and entry without mutating `image`.
///
/// Even when `preferred_base == actual_base` (`delta == 0`), all blocks,
/// entry types, and target bounds are validated fail-closed.
pub fn validate_base_relocations(
    image: &[u8],
    reloc_bytes: &[u8],
    preferred_base: u64,
    actual_base: u64,
) -> Result<RelocStats, RelocError> {
    let delta = compute_delta(preferred_base, actual_base);
    let mut stats = RelocStats {
        blocks: 0,
        dir64_applied: 0,
        absolute_skipped: 0,
    };

    let mut block_offset = 0usize;
    while block_offset < reloc_bytes.len() {
        let remaining = reloc_bytes.len() - block_offset;
        if remaining < RELOC_BLOCK_HEADER_LEN {
            return Err(RelocError::BlockTruncated {
                block_offset,
                size_of_block: RELOC_BLOCK_HEADER_LEN,
                remaining,
            });
        }

        let page_rva =
            read_u32_le(reloc_bytes, block_offset).map_err(|_| RelocError::BlockTruncated {
                block_offset,
                size_of_block: RELOC_BLOCK_HEADER_LEN,
                remaining,
            })?;
        let size_of_block_u32 =
            read_u32_le(reloc_bytes, block_offset + 4).map_err(|_| RelocError::BlockTruncated {
                block_offset,
                size_of_block: RELOC_BLOCK_HEADER_LEN,
                remaining,
            })?;

        if (size_of_block_u32 as usize) < RELOC_BLOCK_HEADER_LEN {
            return Err(RelocError::InvalidBlockSize {
                block_offset,
                size_of_block: size_of_block_u32,
            });
        }
        let size_of_block = size_of_block_u32 as usize;
        if !(size_of_block - RELOC_BLOCK_HEADER_LEN).is_multiple_of(RELOC_ENTRY_LEN) {
            return Err(RelocError::OddBlockSize {
                block_offset,
                size_of_block: size_of_block_u32,
            });
        }
        if size_of_block > remaining {
            return Err(RelocError::BlockTruncated {
                block_offset,
                size_of_block,
                remaining,
            });
        }

        let entries_start = block_offset
            .checked_add(RELOC_BLOCK_HEADER_LEN)
            .ok_or(RelocError::ArithmeticOverflow)?;
        let entries_end = block_offset
            .checked_add(size_of_block)
            .ok_or(RelocError::ArithmeticOverflow)?;

        let mut entry_pos = entries_start;
        while entry_pos < entries_end {
            let entry =
                read_u16_le(reloc_bytes, entry_pos).map_err(|_| RelocError::ArithmeticOverflow)?;
            let reloc_type = entry >> 12;
            let entry_offset = entry & 0x0FFF;

            match reloc_type {
                IMAGE_REL_BASED_ABSOLUTE => {
                    stats.absolute_skipped += 1;
                }
                IMAGE_REL_BASED_DIR64 => {
                    let target_rva = page_rva.checked_add(u32::from(entry_offset)).ok_or(
                        RelocError::TargetOverflow {
                            page_rva,
                            entry_offset,
                        },
                    )?;
                    let target_idx = target_rva as usize;
                    let target_end = target_idx.checked_add(RELOC_DIR64_WIDTH).ok_or(
                        RelocError::TargetOverflow {
                            page_rva,
                            entry_offset,
                        },
                    )?;
                    if target_end > image.len() {
                        return Err(RelocError::TargetOutOfBounds {
                            target_rva,
                            image_len: image.len(),
                        });
                    }
                    if let Some(first_target_rva) = find_overlapping_dir64_target(
                        reloc_bytes,
                        block_offset,
                        entry_pos,
                        target_rva,
                    )? {
                        return Err(RelocError::OverlappingTarget {
                            first_target_rva,
                            second_target_rva: target_rva,
                        });
                    }
                    let old_value = read_u64_le_at(image, target_idx)?;
                    let _ = relocate_value(target_rva, old_value, delta)?;
                    stats.dir64_applied += 1;
                }
                _ => {
                    return Err(RelocError::UnsupportedRelocType {
                        page_rva,
                        entry_offset,
                        reloc_type,
                    });
                }
            }

            entry_pos = entry_pos
                .checked_add(RELOC_ENTRY_LEN)
                .ok_or(RelocError::ArithmeticOverflow)?;
        }

        stats.blocks += 1;
        block_offset = entries_end;
    }

    Ok(stats)
}

/// Validate and apply base relocations to an in-memory PE32+ image buffer.
///
/// Must be invoked before pages are sealed with `W^X` permissions. Because
/// pass 1 validates the entire relocation directory first, an error in any
/// entry leaves `image` completely unchanged.
pub fn apply_base_relocations(
    image: &mut [u8],
    reloc_bytes: &[u8],
    preferred_base: u64,
    actual_base: u64,
) -> Result<RelocStats, RelocError> {
    let stats = validate_base_relocations(image, reloc_bytes, preferred_base, actual_base)?;
    let delta = compute_delta(preferred_base, actual_base);
    if delta == 0 {
        return Ok(stats);
    }

    let mut block_offset = 0usize;
    while block_offset < reloc_bytes.len() {
        let page_rva =
            read_u32_le(reloc_bytes, block_offset).map_err(|_| RelocError::BlockTruncated {
                block_offset,
                size_of_block: RELOC_BLOCK_HEADER_LEN,
                remaining: reloc_bytes.len() - block_offset,
            })?;
        let size_of_block =
            read_u32_le(reloc_bytes, block_offset + 4).map_err(|_| RelocError::BlockTruncated {
                block_offset,
                size_of_block: RELOC_BLOCK_HEADER_LEN,
                remaining: reloc_bytes.len() - block_offset,
            })? as usize;

        let entries_start = block_offset + RELOC_BLOCK_HEADER_LEN;
        let entries_end = block_offset + size_of_block;
        let mut entry_pos = entries_start;
        while entry_pos < entries_end {
            let entry =
                read_u16_le(reloc_bytes, entry_pos).map_err(|_| RelocError::ArithmeticOverflow)?;
            let reloc_type = entry >> 12;
            let entry_offset = entry & 0x0FFF;

            if reloc_type == IMAGE_REL_BASED_DIR64 {
                let target_rva = page_rva.checked_add(u32::from(entry_offset)).ok_or(
                    RelocError::TargetOverflow {
                        page_rva,
                        entry_offset,
                    },
                )?;
                let target_idx = target_rva as usize;
                let old_value = read_u64_le_at(image, target_idx)?;
                let new_value = relocate_value(target_rva, old_value, delta)?;
                image[target_idx..target_idx + RELOC_DIR64_WIDTH]
                    .copy_from_slice(&new_value.to_le_bytes());
            }

            entry_pos += RELOC_ENTRY_LEN;
        }

        block_offset = entries_end;
    }

    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture_8c::STAGE8C_HELLO_PE;
    use crate::stage8c_policy::parse_stage8c_directories;
    use crate::Pe32PlusHeader;

    fn build_stage8c_virtual_image() -> ([u8; 0x4000], usize, usize) {
        let header = Pe32PlusHeader::parse(STAGE8C_HELLO_PE).expect("parse fixture");
        let mut image = [0u8; 0x4000];
        for i in 0..(header.number_of_sections as usize) {
            let sec = header.section(i).expect("section");
            let raw_start = sec.pointer_to_raw_data as usize;
            let raw_len = sec.size_of_raw_data as usize;
            let va = sec.virtual_address as usize;
            image[va..va + raw_len]
                .copy_from_slice(&STAGE8C_HELLO_PE[raw_start..raw_start + raw_len]);
        }
        let dirs = parse_stage8c_directories(STAGE8C_HELLO_PE).expect("dirs");
        let reloc = dirs.basereloc_dir.expect("reloc dir");
        (image, reloc.virtual_address as usize, reloc.size as usize)
    }

    #[test]
    fn applies_positive_and_negative_delta_to_real_compiler_fixture() {
        let (mut img_pos, reloc_va, reloc_sz) = build_stage8c_virtual_image();
        let reloc_bytes = &img_pos[reloc_va..reloc_va + reloc_sz];
        let mut reloc_copy = [0u8; 12];
        reloc_copy.copy_from_slice(reloc_bytes);

        let before = u64::from_le_bytes(img_pos[0x2018..0x2020].try_into().unwrap());
        assert_eq!(before, 0x0000_0080_0000_2000);

        let stats = apply_base_relocations(
            &mut img_pos,
            &reloc_copy,
            0x0000_0080_0000_0000,
            0x0000_0080_0001_0000,
        )
        .expect("positive delta succeeds");
        assert_eq!(
            stats,
            RelocStats {
                blocks: 1,
                dir64_applied: 1,
                absolute_skipped: 1,
            }
        );
        let after_pos = u64::from_le_bytes(img_pos[0x2018..0x2020].try_into().unwrap());
        assert_eq!(after_pos, 0x0000_0080_0001_2000);

        let (mut img_neg, _, _) = build_stage8c_virtual_image();
        apply_base_relocations(
            &mut img_neg,
            &reloc_copy,
            0x0000_0080_0000_0000,
            0x0000_007F_FFFF_0000,
        )
        .expect("negative delta succeeds");
        let after_neg = u64::from_le_bytes(img_neg[0x2018..0x2020].try_into().unwrap());
        assert_eq!(after_neg, 0x0000_007F_FFFF_2000);
    }

    #[test]
    fn rejects_block_size_under_8_odd_and_truncated() {
        let img = [0u8; 0x1000];
        let mut small = [0u8; 8];
        small[4..8].copy_from_slice(&6u32.to_le_bytes());
        assert_eq!(
            validate_base_relocations(&img, &small, 0, 0x1000),
            Err(RelocError::InvalidBlockSize {
                block_offset: 0,
                size_of_block: 6,
            })
        );

        let mut odd = [0u8; 11];
        odd[4..8].copy_from_slice(&11u32.to_le_bytes());
        assert_eq!(
            validate_base_relocations(&img, &odd, 0, 0x1000),
            Err(RelocError::OddBlockSize {
                block_offset: 0,
                size_of_block: 11,
            })
        );

        let mut trunc = [0u8; 10];
        trunc[4..8].copy_from_slice(&12u32.to_le_bytes());
        assert_eq!(
            validate_base_relocations(&img, &trunc, 0, 0x1000),
            Err(RelocError::BlockTruncated {
                block_offset: 0,
                size_of_block: 12,
                remaining: 10,
            })
        );

        assert_eq!(
            validate_base_relocations(&img, &[0u8; 4], 0, 0x1000),
            Err(RelocError::BlockTruncated {
                block_offset: 0,
                size_of_block: 8,
                remaining: 4,
            })
        );
    }

    #[test]
    fn rejects_illegal_reloc_type_and_leaves_image_unchanged() {
        let mut img = [0u8; 0x1000];
        let initial = 0x0000_0000_0000_1234u64;
        img[0x100..0x108].copy_from_slice(&initial.to_le_bytes());

        // Entry 0: valid DIR64 at 0x100. Entry 1: illegal type 3 (HIGHLOW) at 0x200.
        let mut reloc = [0u8; 12];
        reloc[0..4].copy_from_slice(&0x0000u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&12u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x100).to_le_bytes());
        reloc[10..12].copy_from_slice(&((3u16 << 12) | 0x200).to_le_bytes());

        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0, 0x1000),
            Err(RelocError::UnsupportedRelocType {
                page_rva: 0,
                entry_offset: 0x200,
                reloc_type: 3,
            })
        );
        // Atomicity: first entry must NOT have been mutated.
        assert_eq!(
            u64::from_le_bytes(img[0x100..0x108].try_into().unwrap()),
            initial
        );
    }

    #[test]
    fn rejects_target_oob_rva_overflow_and_value_overflow() {
        let mut img = [0u8; 0x10];
        let mut reloc = [0u8; 10];
        reloc[0..4].copy_from_slice(&0u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&10u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x00C).to_le_bytes());
        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0, 0x1000),
            Err(RelocError::TargetOutOfBounds {
                target_rva: 0x00C,
                image_len: 0x10,
            })
        );

        reloc[0..4].copy_from_slice(&0xFFFF_F800u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x0900).to_le_bytes());
        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0, 0x1000),
            Err(RelocError::TargetOverflow {
                page_rva: 0xFFFF_F800,
                entry_offset: 0x0900,
            })
        );

        // Value overflow (u64::MAX + positive delta)
        let mut img_val = [0u8; 0x10];
        img_val[0..8].copy_from_slice(&u64::MAX.to_le_bytes());
        reloc[0..4].copy_from_slice(&0u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&(10u16 << 12).to_le_bytes());
        assert_eq!(
            apply_base_relocations(&mut img_val, &reloc, 0, 0x1000),
            Err(RelocError::ValueOverflow {
                target_rva: 0,
                value: u64::MAX,
                delta: 0x1000,
            })
        );

        // Value underflow (0 - 0x1000)
        img_val[0..8].copy_from_slice(&0u64.to_le_bytes());
        assert_eq!(
            apply_base_relocations(&mut img_val, &reloc, 0x1000, 0),
            Err(RelocError::ValueOverflow {
                target_rva: 0,
                value: 0,
                delta: -0x1000,
            })
        );
    }

    #[test]
    fn zero_delta_still_validates_entries() {
        let mut img = [0u8; 0x10];
        let mut reloc = [0u8; 10];
        reloc[0..4].copy_from_slice(&0u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&10u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&(3u16 << 12).to_le_bytes());
        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0x1000, 0x1000),
            Err(RelocError::UnsupportedRelocType {
                page_rva: 0,
                entry_offset: 0,
                reloc_type: 3,
            })
        );
    }

    #[test]
    fn rejects_duplicate_dir64_target_and_leaves_image_unchanged() {
        let mut img = [0u8; 0x1000];
        let initial = 0x0000_0000_0000_1234u64;
        img[0x100..0x108].copy_from_slice(&initial.to_le_bytes());

        let mut reloc = [0u8; 12];
        reloc[0..4].copy_from_slice(&0u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&12u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x100).to_le_bytes());
        reloc[10..12].copy_from_slice(&((10u16 << 12) | 0x100).to_le_bytes());

        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0, 0x1000),
            Err(RelocError::OverlappingTarget {
                first_target_rva: 0x100,
                second_target_rva: 0x100,
            })
        );
        assert_eq!(
            u64::from_le_bytes(img[0x100..0x108].try_into().unwrap()),
            initial
        );
    }

    #[test]
    fn rejects_partially_overlapping_dir64_targets() {
        let mut img = [0u8; 0x1000];
        let initial_a = 0x0000_0000_0000_2000u64;
        let initial_b = 0x0000_0000_0000_3000u64;
        img[0x100..0x108].copy_from_slice(&initial_a.to_le_bytes());
        img[0x108..0x110].copy_from_slice(&initial_b.to_le_bytes());

        let mut reloc = [0u8; 12];
        reloc[0..4].copy_from_slice(&0u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&12u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x100).to_le_bytes());
        reloc[10..12].copy_from_slice(&((10u16 << 12) | 0x104).to_le_bytes());

        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0, 0x1000),
            Err(RelocError::OverlappingTarget {
                first_target_rva: 0x100,
                second_target_rva: 0x104,
            })
        );
        assert_eq!(
            u64::from_le_bytes(img[0x100..0x108].try_into().unwrap()),
            initial_a
        );
        assert_eq!(
            u64::from_le_bytes(img[0x108..0x110].try_into().unwrap()),
            initial_b
        );
    }

    #[test]
    fn rejects_cross_block_overlapping_dir64_targets() {
        let mut img = [0u8; 0x2000];
        let initial = 0x0000_0000_0000_4000u64;
        img[0x0FFC..0x1004].copy_from_slice(&initial.to_le_bytes());

        let mut reloc = [0u8; 20];
        // Block 0: page_rva = 0x0000, DIR64 at 0x0FFC -> [0x0FFC, 0x1004)
        reloc[0..4].copy_from_slice(&0x0000u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&10u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x0FFC).to_le_bytes());
        // Block 1: page_rva = 0x1000, DIR64 at 0x0000 -> [0x1000, 0x1008)
        reloc[10..14].copy_from_slice(&0x1000u32.to_le_bytes());
        reloc[14..18].copy_from_slice(&10u32.to_le_bytes());
        reloc[18..20].copy_from_slice(&((10u16 << 12) | 0x0000).to_le_bytes());

        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0, 0x1000),
            Err(RelocError::OverlappingTarget {
                first_target_rva: 0x0FFC,
                second_target_rva: 0x1000,
            })
        );
        assert_eq!(
            u64::from_le_bytes(img[0x0FFC..0x1004].try_into().unwrap()),
            initial
        );
    }

    #[test]
    fn allows_adjacent_non_overlapping_dir64_targets() {
        let mut img = [0u8; 0x1000];
        let a = 0x0000_0000_0000_1000u64;
        let b = 0x0000_0000_0000_2000u64;
        img[0x100..0x108].copy_from_slice(&a.to_le_bytes());
        img[0x108..0x110].copy_from_slice(&b.to_le_bytes());

        let mut reloc = [0u8; 12];
        reloc[0..4].copy_from_slice(&0u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&12u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x100).to_le_bytes());
        reloc[10..12].copy_from_slice(&((10u16 << 12) | 0x108).to_le_bytes());

        let stats = apply_base_relocations(&mut img, &reloc, 0, 0x5000).expect("adjacent valid");
        assert_eq!(
            stats,
            RelocStats {
                blocks: 1,
                dir64_applied: 2,
                absolute_skipped: 0,
            }
        );
        assert_eq!(
            u64::from_le_bytes(img[0x100..0x108].try_into().unwrap()),
            a + 0x5000
        );
        assert_eq!(
            u64::from_le_bytes(img[0x108..0x110].try_into().unwrap()),
            b + 0x5000
        );
    }

    #[test]
    fn zero_delta_still_rejects_duplicate_dir64_target() {
        let mut img = [0u8; 0x1000];
        let mut reloc = [0u8; 12];
        reloc[0..4].copy_from_slice(&0u32.to_le_bytes());
        reloc[4..8].copy_from_slice(&12u32.to_le_bytes());
        reloc[8..10].copy_from_slice(&((10u16 << 12) | 0x100).to_le_bytes());
        reloc[10..12].copy_from_slice(&((10u16 << 12) | 0x100).to_le_bytes());

        assert_eq!(
            apply_base_relocations(&mut img, &reloc, 0x1000, 0x1000),
            Err(RelocError::OverlappingTarget {
                first_target_rva: 0x100,
                second_target_rva: 0x100,
            })
        );
    }
}
