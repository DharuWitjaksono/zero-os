#![no_std]
#![forbid(unsafe_code)]

//! Read-only, fail-closed PE32+ (`x86_64` Console) header parser for ZERO OS Stage 8a.

pub const DOS_MAGIC: u16 = 0x5A4D;
pub const DOS_MIN_LEN: usize = 0x40;
pub const E_LFANEW_OFFSET: usize = 0x3C;

pub const PE_SIGNATURE: [u8; 4] = *b"PE\0\0";
pub const COFF_HEADER_LEN: usize = 20;
pub const PE32_PLUS_MAGIC: u16 = 0x020B;
pub const PE32_PLUS_OPT_MIN_LEN: usize = 112;
pub const DATA_DIR_ENTRY_LEN: usize = 8;
pub const DATA_DIR_IMPORT_INDEX: usize = 1;
pub const SECTION_HEADER_LEN: usize = 40;
pub const MAX_SECTIONS: usize = 96;

pub const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
pub const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
pub const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeError {
    BufferTooShort,
    InvalidDosMagic,
    InvalidLfanew,
    InvalidPeSignature,
    UnsupportedMachine(u16),
    InvalidOptionalHeaderSize,
    InvalidOptionalMagic(u16),
    UnsupportedSubsystem(u16),
    DataDirectoryOutOfBounds,
    ArithmeticOverflow,
    TooManySections,
    SectionTableOutOfBounds,
    SectionRawDataOutOfBounds,
    SectionOverlap,
    EntryPointNotInExecutableSection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataDirectory {
    pub virtual_address: u32,
    pub size: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionHeader {
    pub name: [u8; 8],
    pub virtual_size: u32,
    pub virtual_address: u32,
    pub size_of_raw_data: u32,
    pub pointer_to_raw_data: u32,
    pub characteristics: u32,
}

impl SectionHeader {
    pub fn is_executable(&self) -> bool {
        (self.characteristics & IMAGE_SCN_MEM_EXECUTE) != 0
    }

    pub fn is_bss(&self) -> bool {
        self.size_of_raw_data == 0 && self.virtual_size > 0
    }

    pub fn virtual_span(&self) -> Result<(u64, u64), PeError> {
        let span = self.virtual_size.max(self.size_of_raw_data) as u64;
        let start = self.virtual_address as u64;
        let end = start.checked_add(span).ok_or(PeError::ArithmeticOverflow)?;
        Ok((start, end))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pe32PlusHeader<'a> {
    pub machine: u16,
    pub number_of_sections: u16,
    pub characteristics: u16,
    pub entry_point_rva: u32,
    pub image_base: u64,
    pub section_alignment: u32,
    pub file_alignment: u32,
    pub size_of_image: u32,
    pub size_of_headers: u32,
    pub subsystem: u16,
    pub number_of_rva_and_sizes: u32,
    pub import_dir: Option<DataDirectory>,
    section_table_bytes: &'a [u8],
}

impl<'a> Pe32PlusHeader<'a> {
    /// Parse a PE32+ `x86_64` Console image from an untrusted byte slice.
    pub fn parse(buf: &'a [u8]) -> Result<Self, PeError> {
        if buf.len() < DOS_MIN_LEN {
            return Err(PeError::BufferTooShort);
        }

        let dos_magic = read_u16_le(buf, 0)?;
        if dos_magic != DOS_MAGIC {
            return Err(PeError::InvalidDosMagic);
        }

        let e_lfanew_u32 = read_u32_le(buf, E_LFANEW_OFFSET)?;
        let e_lfanew = e_lfanew_u32 as usize;
        if e_lfanew < DOS_MIN_LEN {
            return Err(PeError::InvalidLfanew);
        }

        let coff_off = e_lfanew
            .checked_add(PE_SIGNATURE.len())
            .ok_or(PeError::InvalidLfanew)?;
        let opt_off = coff_off
            .checked_add(COFF_HEADER_LEN)
            .ok_or(PeError::InvalidLfanew)?;
        if opt_off > buf.len() {
            return Err(PeError::BufferTooShort);
        }

        if buf[e_lfanew..coff_off] != PE_SIGNATURE {
            return Err(PeError::InvalidPeSignature);
        }

        let machine = read_u16_le(buf, coff_off)?;
        if machine != IMAGE_FILE_MACHINE_AMD64 {
            return Err(PeError::UnsupportedMachine(machine));
        }
        let number_of_sections = read_u16_le(buf, coff_off + 2)?;
        if (number_of_sections as usize) > MAX_SECTIONS {
            return Err(PeError::TooManySections);
        }
        let size_of_optional_header = read_u16_le(buf, coff_off + 16)? as usize;
        let characteristics = read_u16_le(buf, coff_off + 18)?;

        if size_of_optional_header < PE32_PLUS_OPT_MIN_LEN {
            return Err(PeError::InvalidOptionalHeaderSize);
        }

        let opt_end = opt_off
            .checked_add(size_of_optional_header)
            .ok_or(PeError::ArithmeticOverflow)?;
        if opt_end > buf.len() {
            return Err(PeError::BufferTooShort);
        }

        let opt_magic = read_u16_le(buf, opt_off)?;
        if opt_magic != PE32_PLUS_MAGIC {
            return Err(PeError::InvalidOptionalMagic(opt_magic));
        }

        let entry_point_rva = read_u32_le(buf, opt_off + 16)?;
        let image_base = read_u64_le(buf, opt_off + 24)?;
        let section_alignment = read_u32_le(buf, opt_off + 32)?;
        let file_alignment = read_u32_le(buf, opt_off + 36)?;
        let size_of_image = read_u32_le(buf, opt_off + 56)?;
        let size_of_headers = read_u32_le(buf, opt_off + 60)?;
        let subsystem = read_u16_le(buf, opt_off + 68)?;
        if subsystem != IMAGE_SUBSYSTEM_WINDOWS_CUI {
            return Err(PeError::UnsupportedSubsystem(subsystem));
        }

        let number_of_rva_and_sizes = read_u32_le(buf, opt_off + 108)?;
        let dirs_byte_len = (number_of_rva_and_sizes as usize)
            .checked_mul(DATA_DIR_ENTRY_LEN)
            .ok_or(PeError::DataDirectoryOutOfBounds)?;
        let min_opt_for_dirs = PE32_PLUS_OPT_MIN_LEN
            .checked_add(dirs_byte_len)
            .ok_or(PeError::DataDirectoryOutOfBounds)?;
        if size_of_optional_header < min_opt_for_dirs {
            return Err(PeError::DataDirectoryOutOfBounds);
        }

        let import_dir = if (number_of_rva_and_sizes as usize) > DATA_DIR_IMPORT_INDEX {
            let dir_off =
                opt_off + PE32_PLUS_OPT_MIN_LEN + DATA_DIR_IMPORT_INDEX * DATA_DIR_ENTRY_LEN;
            let virtual_address = read_u32_le(buf, dir_off)?;
            let size = read_u32_le(buf, dir_off + 4)?;
            if virtual_address == 0 || size == 0 {
                None
            } else {
                Some(DataDirectory {
                    virtual_address,
                    size,
                })
            }
        } else {
            None
        };

        let sec_table_len = (number_of_sections as usize)
            .checked_mul(SECTION_HEADER_LEN)
            .ok_or(PeError::ArithmeticOverflow)?;
        let sec_table_end = opt_end
            .checked_add(sec_table_len)
            .ok_or(PeError::ArithmeticOverflow)?;
        if sec_table_end > buf.len() {
            return Err(PeError::SectionTableOutOfBounds);
        }

        let section_table_bytes = &buf[opt_end..sec_table_end];
        let count = number_of_sections as usize;
        let mut entry_in_exec = false;

        for i in 0..count {
            let sec_i = parse_section_at(section_table_bytes, i)?;
            if sec_i.size_of_raw_data > 0 {
                let raw_end = (sec_i.pointer_to_raw_data as usize)
                    .checked_add(sec_i.size_of_raw_data as usize)
                    .ok_or(PeError::ArithmeticOverflow)?;
                if raw_end > buf.len() {
                    return Err(PeError::SectionRawDataOutOfBounds);
                }
            }

            let (i_start, i_end) = sec_i.virtual_span()?;
            if i_end > i_start {
                let ep = entry_point_rva as u64;
                if sec_i.is_executable() && ep >= i_start && ep < i_end {
                    entry_in_exec = true;
                }

                for j in (i + 1)..count {
                    let sec_j = parse_section_at(section_table_bytes, j)?;
                    let (j_start, j_end) = sec_j.virtual_span()?;
                    if j_end > j_start && i_start < j_end && j_start < i_end {
                        return Err(PeError::SectionOverlap);
                    }
                }
            }
        }

        if !entry_in_exec {
            return Err(PeError::EntryPointNotInExecutableSection);
        }

        Ok(Self {
            machine,
            number_of_sections,
            characteristics,
            entry_point_rva,
            image_base,
            section_alignment,
            file_alignment,
            size_of_image,
            size_of_headers,
            subsystem,
            number_of_rva_and_sizes,
            import_dir,
            section_table_bytes,
        })
    }

    pub fn section(&self, index: usize) -> Option<SectionHeader> {
        if index >= self.number_of_sections as usize {
            return None;
        }
        parse_section_at(self.section_table_bytes, index).ok()
    }
}



/// Lower bound (inclusive) of the Stage 8b user virtual-address window.
pub const USER_MIN_VA: u64 = 0x0000_0080_0000_0000;
/// Upper bound (exclusive) of the Stage 8b user virtual-address window.
pub const USER_MAX_VA: u64 = 0x0000_8000_0000_0000;
/// Required PE image-base alignment (64 KiB).
pub const IMAGE_BASE_ALIGNMENT: u64 = 0x1_0000;
pub const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
pub const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

/// Errors produced by the independent Stage 8b strict-layout gate.
///
/// Parse preserves the original Stage 8a parser error without changing the
/// parser's behavior or adding Stage 8b constraints to Pe32PlusHeader::parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrictLayoutError {
    Parse(PeError),
    ArithmeticOverflow,
    ImageBaseUnaligned,
    ImageRangeOutsideUserSpace,
    FileAlignmentInvalid,
    SectionAlignmentInvalid,
    SizeOfImageZero,
    SizeOfImageUnaligned,
    SizeOfImageTooSmall,
    SizeOfHeadersZero,
    SizeOfHeadersUnaligned,
    SizeOfHeadersBeforeSectionTable,
    SizeOfHeadersOutOfBounds,
    SizeOfHeadersExceedsImage,
    SectionVirtualAddressUnaligned { index: usize },
    SectionVirtualAddressNotAscending { index: usize },
    SectionVirtualOverlap { index: usize },
    SectionRawDataOutOfBounds { index: usize },
    SectionRawDataOverlap { first: usize, second: usize },
    WritableExecutableSection { index: usize },
    InvalidSectionPermissions { index: usize },
    DataDirectoryCountTooSmall,
    DataDirectoryNotEmpty { index: usize },
    EntryPointNotInExecutableSection,
}

/// Validate the constrained Stage 8b PE32+ executable profile.
///
/// This is deliberately separate from Pe32PlusHeader::parse: callers that
/// only need the Stage 8a read-only parser retain its original acceptance
/// behavior. The input is parsed again here so the header metadata and raw
/// directory bytes always come from the same untrusted buffer.
pub fn validate_stage8b_layout(buf: &[u8]) -> Result<(), StrictLayoutError> {
    let header = Pe32PlusHeader::parse(buf).map_err(StrictLayoutError::Parse)?;

    if header.image_base & (IMAGE_BASE_ALIGNMENT - 1) != 0 {
        return Err(StrictLayoutError::ImageBaseUnaligned);
    }
    let image_end = header
        .image_base
        .checked_add(u64::from(header.size_of_image))
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    if header.image_base < USER_MIN_VA
        || header.image_base >= USER_MAX_VA
        || image_end > USER_MAX_VA
    {
        return Err(StrictLayoutError::ImageRangeOutsideUserSpace);
    }

    let file_alignment = header.file_alignment;
    if !(512..=65_536).contains(&file_alignment) || !file_alignment.is_power_of_two() {
        return Err(StrictLayoutError::FileAlignmentInvalid);
    }
    if header.section_alignment != 4096 {
        return Err(StrictLayoutError::SectionAlignmentInvalid);
    }

    if header.size_of_image == 0 {
        return Err(StrictLayoutError::SizeOfImageZero);
    }
    if header.size_of_image % header.section_alignment != 0 {
        return Err(StrictLayoutError::SizeOfImageUnaligned);
    }

    // Recompute the complete section-table end using checked offsets rather
    // than assuming the parsed slice's location or using unchecked arithmetic.
    let e_lfanew = read_u32_le(buf, E_LFANEW_OFFSET)
        .map_err(StrictLayoutError::Parse)? as usize;
    let coff_off = e_lfanew
        .checked_add(PE_SIGNATURE.len())
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let opt_off = coff_off
        .checked_add(COFF_HEADER_LEN)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let optional_header_size = read_u16_le(
        buf,
        coff_off
            .checked_add(16)
            .ok_or(StrictLayoutError::ArithmeticOverflow)?,
    )
    .map_err(StrictLayoutError::Parse)? as usize;
    let optional_header_end = opt_off
        .checked_add(optional_header_size)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let section_table_len = (header.number_of_sections as usize)
        .checked_mul(SECTION_HEADER_LEN)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let section_table_end = optional_header_end
        .checked_add(section_table_len)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    if section_table_end > buf.len() {
        return Err(StrictLayoutError::Parse(PeError::SectionTableOutOfBounds));
    }

    if header.size_of_headers == 0 {
        return Err(StrictLayoutError::SizeOfHeadersZero);
    }
    if header.size_of_headers % file_alignment != 0 {
        return Err(StrictLayoutError::SizeOfHeadersUnaligned);
    }
    if (header.size_of_headers as usize) < section_table_end {
        return Err(StrictLayoutError::SizeOfHeadersBeforeSectionTable);
    }
    if (header.size_of_headers as usize) > buf.len() {
        return Err(StrictLayoutError::SizeOfHeadersOutOfBounds);
    }
    if header.size_of_headers > header.size_of_image {
        return Err(StrictLayoutError::SizeOfHeadersExceedsImage);
    }

    // NumberOfRvaAndSizes must make the TLS entry inspectable. Read the raw
    // directory pairs directly: Stage 8a intentionally folds half-zero Import
    // entries into None, which is not sufficient for this strict profile.
    if header.number_of_rva_and_sizes <= 9 {
        return Err(StrictLayoutError::DataDirectoryCountTooSmall);
    }
    let directory_base = opt_off
        .checked_add(PE32_PLUS_OPT_MIN_LEN)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    for index in [1usize, 5usize, 9usize] {
        let entry_offset = index
            .checked_mul(DATA_DIR_ENTRY_LEN)
            .and_then(|offset| directory_base.checked_add(offset))
            .ok_or(StrictLayoutError::ArithmeticOverflow)?;
        let size_offset = entry_offset
            .checked_add(4)
            .ok_or(StrictLayoutError::ArithmeticOverflow)?;
        let virtual_address =
            read_u32_le(buf, entry_offset).map_err(StrictLayoutError::Parse)?;
        let size = read_u32_le(buf, size_offset).map_err(StrictLayoutError::Parse)?;
        if virtual_address != 0 || size != 0 {
            return Err(StrictLayoutError::DataDirectoryNotEmpty { index });
        }
    }

    let mut previous_virtual_address: Option<u32> = None;
    let mut previous_virtual_end = 0u64;
    let mut maximum_virtual_end = 0u64;
    let mut entry_point_in_valid_executable_section = false;
    let entry_point = u64::from(header.entry_point_rva);

    for index in 0..(header.number_of_sections as usize) {
        let section = header.section(index).ok_or(StrictLayoutError::Parse(
            PeError::SectionTableOutOfBounds,
        ))?;
        let virtual_start = u64::from(section.virtual_address);

        if section.virtual_address % header.section_alignment != 0 {
            return Err(StrictLayoutError::SectionVirtualAddressUnaligned { index });
        }
        if let Some(previous) = previous_virtual_address {
            if section.virtual_address <= previous {
                return Err(StrictLayoutError::SectionVirtualAddressNotAscending { index });
            }
            if virtual_start < previous_virtual_end {
                return Err(StrictLayoutError::SectionVirtualOverlap { index });
            }
        }

        let virtual_extent = u64::from(section.virtual_size.max(section.size_of_raw_data));
        let virtual_end = virtual_start
            .checked_add(virtual_extent)
            .ok_or(StrictLayoutError::ArithmeticOverflow)?;
        if virtual_end > maximum_virtual_end {
            maximum_virtual_end = virtual_end;
        }
        previous_virtual_address = Some(section.virtual_address);
        previous_virtual_end = virtual_end;

        let permissions = section.characteristics
            & (IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE);
        if permissions == (IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE) {
            return Err(StrictLayoutError::WritableExecutableSection { index });
        }
        let read_only_executable = IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE;
        let read_only_non_executable = IMAGE_SCN_MEM_READ;
        let read_write_non_executable = IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE;
        if permissions != read_only_executable
            && permissions != read_only_non_executable
            && permissions != read_write_non_executable
        {
            return Err(StrictLayoutError::InvalidSectionPermissions { index });
        }

        if permissions == read_only_executable
            && entry_point >= virtual_start
            && entry_point < virtual_end
        {
            entry_point_in_valid_executable_section = true;
        }

        if section.size_of_raw_data > 0 {
            let raw_start = section.pointer_to_raw_data as usize;
            let raw_end = raw_start
                .checked_add(section.size_of_raw_data as usize)
                .ok_or(StrictLayoutError::ArithmeticOverflow)?;
            if raw_end > buf.len() {
                return Err(StrictLayoutError::SectionRawDataOutOfBounds { index });
            }

            // Raw-file overlap is independent of virtual overlap and is
            // checked against every earlier non-empty raw interval.
            for previous_index in 0..index {
                let previous_section = header.section(previous_index).ok_or(
                    StrictLayoutError::Parse(PeError::SectionTableOutOfBounds),
                )?;
                if previous_section.size_of_raw_data == 0 {
                    continue;
                }
                let previous_raw_start = previous_section.pointer_to_raw_data as usize;
                let previous_raw_end = previous_raw_start
                    .checked_add(previous_section.size_of_raw_data as usize)
                    .ok_or(StrictLayoutError::ArithmeticOverflow)?;
                if previous_raw_end > buf.len() {
                    return Err(StrictLayoutError::SectionRawDataOutOfBounds {
                        index: previous_index,
                    });
                }
                if raw_start < previous_raw_end && previous_raw_start < raw_end {
                    return Err(StrictLayoutError::SectionRawDataOverlap {
                        first: previous_index,
                        second: index,
                    });
                }
            }
        }
    }

    if maximum_virtual_end > u64::from(header.size_of_image) {
        return Err(StrictLayoutError::SizeOfImageTooSmall);
    }
    if !entry_point_in_valid_executable_section {
        return Err(StrictLayoutError::EntryPointNotInExecutableSection);
    }

    Ok(())
}



/// Lower bound (inclusive) of the Stage 8b user virtual-address window.
pub const USER_MIN_VA: u64 = 0x0000_0080_0000_0000;
/// Upper bound (exclusive) of the Stage 8b user virtual-address window.
pub const USER_MAX_VA: u64 = 0x0000_8000_0000_0000;
/// Required PE image-base alignment (64 KiB).
pub const IMAGE_BASE_ALIGNMENT: u64 = 0x1_0000;
pub const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
pub const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

/// Errors produced by the independent Stage 8b strict-layout gate.
///
/// Parse preserves the original Stage 8a parser error without changing the
/// parser's behavior or adding Stage 8b constraints to Pe32PlusHeader::parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrictLayoutError {
    Parse(PeError),
    ArithmeticOverflow,
    ImageBaseUnaligned,
    ImageRangeOutsideUserSpace,
    FileAlignmentInvalid,
    SectionAlignmentInvalid,
    SizeOfImageZero,
    SizeOfImageUnaligned,
    SizeOfImageTooSmall,
    SizeOfHeadersZero,
    SizeOfHeadersUnaligned,
    SizeOfHeadersBeforeSectionTable,
    SizeOfHeadersOutOfBounds,
    SizeOfHeadersExceedsImage,
    SectionVirtualAddressUnaligned { index: usize },
    SectionVirtualAddressNotAscending { index: usize },
    SectionVirtualOverlap { index: usize },
    SectionRawDataOutOfBounds { index: usize },
    SectionRawDataOverlap { first: usize, second: usize },
    WritableExecutableSection { index: usize },
    InvalidSectionPermissions { index: usize },
    DataDirectoryCountTooSmall,
    DataDirectoryNotEmpty { index: usize },
    EntryPointNotInExecutableSection,
}

/// Validate the constrained Stage 8b PE32+ executable profile.
///
/// This is deliberately separate from Pe32PlusHeader::parse: callers that
/// only need the Stage 8a read-only parser retain its original acceptance
/// behavior. The input is parsed again here so the header metadata and raw
/// directory bytes always come from the same untrusted buffer.
pub fn validate_stage8b_layout(buf: &[u8]) -> Result<(), StrictLayoutError> {
    let header = Pe32PlusHeader::parse(buf).map_err(StrictLayoutError::Parse)?;

    if header.image_base & (IMAGE_BASE_ALIGNMENT - 1) != 0 {
        return Err(StrictLayoutError::ImageBaseUnaligned);
    }
    let image_end = header
        .image_base
        .checked_add(u64::from(header.size_of_image))
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    if header.image_base < USER_MIN_VA
        || header.image_base >= USER_MAX_VA
        || image_end > USER_MAX_VA
    {
        return Err(StrictLayoutError::ImageRangeOutsideUserSpace);
    }

    let file_alignment = header.file_alignment;
    if !(512..=65_536).contains(&file_alignment) || !file_alignment.is_power_of_two() {
        return Err(StrictLayoutError::FileAlignmentInvalid);
    }
    if header.section_alignment != 4096 {
        return Err(StrictLayoutError::SectionAlignmentInvalid);
    }

    if header.size_of_image == 0 {
        return Err(StrictLayoutError::SizeOfImageZero);
    }
    if header.size_of_image % header.section_alignment != 0 {
        return Err(StrictLayoutError::SizeOfImageUnaligned);
    }

    // Recompute the complete section-table end using checked offsets rather
    // than assuming the parsed slice's location or using unchecked arithmetic.
    let e_lfanew = read_u32_le(buf, E_LFANEW_OFFSET)
        .map_err(StrictLayoutError::Parse)? as usize;
    let coff_off = e_lfanew
        .checked_add(PE_SIGNATURE.len())
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let opt_off = coff_off
        .checked_add(COFF_HEADER_LEN)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let optional_header_size = read_u16_le(
        buf,
        coff_off
            .checked_add(16)
            .ok_or(StrictLayoutError::ArithmeticOverflow)?,
    )
    .map_err(StrictLayoutError::Parse)? as usize;
    let optional_header_end = opt_off
        .checked_add(optional_header_size)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let section_table_len = (header.number_of_sections as usize)
        .checked_mul(SECTION_HEADER_LEN)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    let section_table_end = optional_header_end
        .checked_add(section_table_len)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    if section_table_end > buf.len() {
        return Err(StrictLayoutError::Parse(PeError::SectionTableOutOfBounds));
    }

    if header.size_of_headers == 0 {
        return Err(StrictLayoutError::SizeOfHeadersZero);
    }
    if header.size_of_headers % file_alignment != 0 {
        return Err(StrictLayoutError::SizeOfHeadersUnaligned);
    }
    if (header.size_of_headers as usize) < section_table_end {
        return Err(StrictLayoutError::SizeOfHeadersBeforeSectionTable);
    }
    if (header.size_of_headers as usize) > buf.len() {
        return Err(StrictLayoutError::SizeOfHeadersOutOfBounds);
    }
    if header.size_of_headers > header.size_of_image {
        return Err(StrictLayoutError::SizeOfHeadersExceedsImage);
    }

    // NumberOfRvaAndSizes must make the TLS entry inspectable. Read the raw
    // directory pairs directly: Stage 8a intentionally folds half-zero Import
    // entries into None, which is not sufficient for this strict profile.
    if header.number_of_rva_and_sizes <= 9 {
        return Err(StrictLayoutError::DataDirectoryCountTooSmall);
    }
    let directory_base = opt_off
        .checked_add(PE32_PLUS_OPT_MIN_LEN)
        .ok_or(StrictLayoutError::ArithmeticOverflow)?;
    for index in [1usize, 5usize, 9usize] {
        let entry_offset = index
            .checked_mul(DATA_DIR_ENTRY_LEN)
            .and_then(|offset| directory_base.checked_add(offset))
            .ok_or(StrictLayoutError::ArithmeticOverflow)?;
        let size_offset = entry_offset
            .checked_add(4)
            .ok_or(StrictLayoutError::ArithmeticOverflow)?;
        let virtual_address =
            read_u32_le(buf, entry_offset).map_err(StrictLayoutError::Parse)?;
        let size = read_u32_le(buf, size_offset).map_err(StrictLayoutError::Parse)?;
        if virtual_address != 0 || size != 0 {
            return Err(StrictLayoutError::DataDirectoryNotEmpty { index });
        }
    }

    let mut previous_virtual_address: Option<u32> = None;
    let mut previous_virtual_end = 0u64;
    let mut maximum_virtual_end = 0u64;
    let mut entry_point_in_valid_executable_section = false;
    let entry_point = u64::from(header.entry_point_rva);

    for index in 0..(header.number_of_sections as usize) {
        let section = header.section(index).ok_or(StrictLayoutError::Parse(
            PeError::SectionTableOutOfBounds,
        ))?;
        let virtual_start = u64::from(section.virtual_address);

        if section.virtual_address % header.section_alignment != 0 {
            return Err(StrictLayoutError::SectionVirtualAddressUnaligned { index });
        }
        if let Some(previous) = previous_virtual_address {
            if section.virtual_address <= previous {
                return Err(StrictLayoutError::SectionVirtualAddressNotAscending { index });
            }
            if virtual_start < previous_virtual_end {
                return Err(StrictLayoutError::SectionVirtualOverlap { index });
            }
        }

        let virtual_extent = u64::from(section.virtual_size.max(section.size_of_raw_data));
        let virtual_end = virtual_start
            .checked_add(virtual_extent)
            .ok_or(StrictLayoutError::ArithmeticOverflow)?;
        if virtual_end > maximum_virtual_end {
            maximum_virtual_end = virtual_end;
        }
        previous_virtual_address = Some(section.virtual_address);
        previous_virtual_end = virtual_end;

        let permissions = section.characteristics
            & (IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE);
        if permissions == (IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE) {
            return Err(StrictLayoutError::WritableExecutableSection { index });
        }
        let read_only_executable = IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE;
        let read_only_non_executable = IMAGE_SCN_MEM_READ;
        let read_write_non_executable = IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE;
        if permissions != read_only_executable
            && permissions != read_only_non_executable
            && permissions != read_write_non_executable
        {
            return Err(StrictLayoutError::InvalidSectionPermissions { index });
        }

        if permissions == read_only_executable
            && entry_point >= virtual_start
            && entry_point < virtual_end
        {
            entry_point_in_valid_executable_section = true;
        }

        if section.size_of_raw_data > 0 {
            let raw_start = section.pointer_to_raw_data as usize;
            let raw_end = raw_start
                .checked_add(section.size_of_raw_data as usize)
                .ok_or(StrictLayoutError::ArithmeticOverflow)?;
            if raw_end > buf.len() {
                return Err(StrictLayoutError::SectionRawDataOutOfBounds { index });
            }

            // Raw-file overlap is independent of virtual overlap and is
            // checked against every earlier non-empty raw interval.
            for previous_index in 0..index {
                let previous_section = header.section(previous_index).ok_or(
                    StrictLayoutError::Parse(PeError::SectionTableOutOfBounds),
                )?;
                if previous_section.size_of_raw_data == 0 {
                    continue;
                }
                let previous_raw_start = previous_section.pointer_to_raw_data as usize;
                let previous_raw_end = previous_raw_start
                    .checked_add(previous_section.size_of_raw_data as usize)
                    .ok_or(StrictLayoutError::ArithmeticOverflow)?;
                if previous_raw_end > buf.len() {
                    return Err(StrictLayoutError::SectionRawDataOutOfBounds {
                        index: previous_index,
                    });
                }
                if raw_start < previous_raw_end && previous_raw_start < raw_end {
                    return Err(StrictLayoutError::SectionRawDataOverlap {
                        first: previous_index,
                        second: index,
                    });
                }
            }
        }
    }

    if maximum_virtual_end > u64::from(header.size_of_image) {
        return Err(StrictLayoutError::SizeOfImageTooSmall);
    }
    if !entry_point_in_valid_executable_section {
        return Err(StrictLayoutError::EntryPointNotInExecutableSection);
    }

    Ok(())
}

fn parse_section_at(table: &[u8], index: usize) -> Result<SectionHeader, PeError> {
    let off = index
        .checked_mul(SECTION_HEADER_LEN)
        .ok_or(PeError::ArithmeticOverflow)?;
    let end = off
        .checked_add(SECTION_HEADER_LEN)
        .ok_or(PeError::ArithmeticOverflow)?;
    if end > table.len() {
        return Err(PeError::SectionTableOutOfBounds);
    }

    let mut name = [0u8; 8];
    name.copy_from_slice(&table[off..off + 8]);

    Ok(SectionHeader {
        name,
        virtual_size: read_u32_le(table, off + 8)?,
        virtual_address: read_u32_le(table, off + 12)?,
        size_of_raw_data: read_u32_le(table, off + 16)?,
        pointer_to_raw_data: read_u32_le(table, off + 20)?,
        characteristics: read_u32_le(table, off + 36)?,
    })
}

fn read_u16_le(buf: &[u8], offset: usize) -> Result<u16, PeError> {
    let end = offset.checked_add(2).ok_or(PeError::ArithmeticOverflow)?;
    if end > buf.len() {
        return Err(PeError::BufferTooShort);
    }
    let bytes = [buf[offset], buf[offset + 1]];
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32_le(buf: &[u8], offset: usize) -> Result<u32, PeError> {
    let end = offset.checked_add(4).ok_or(PeError::ArithmeticOverflow)?;
    if end > buf.len() {
        return Err(PeError::BufferTooShort);
    }
    let bytes = [
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ];
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64_le(buf: &[u8], offset: usize) -> Result<u64, PeError> {
    let end = offset.checked_add(8).ok_or(PeError::ArithmeticOverflow)?;
    if end > buf.len() {
        return Err(PeError::BufferTooShort);
    }
    let bytes = [
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
        buf[offset + 4],
        buf[offset + 5],
        buf[offset + 6],
        buf[offset + 7],
    ];
    Ok(u64::from_le_bytes(bytes))
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::vec;
    use std::vec::Vec;

    const LFANEW: usize = 0x40;
    const COFF_OFF: usize = LFANEW + 4;
    const OPT_OFF: usize = COFF_OFF + COFF_HEADER_LEN;
    const NUM_DIRS: usize = 16;
    const OPT_SIZE: usize = PE32_PLUS_OPT_MIN_LEN + NUM_DIRS * DATA_DIR_ENTRY_LEN;
    const SEC_OFF: usize = OPT_OFF + OPT_SIZE;

    fn write_u16(buf: &mut [u8], off: usize, v: u16) {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn write_u32(buf: &mut [u8], off: usize, v: u32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn write_u64(buf: &mut [u8], off: usize, v: u64) {
        buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    fn build_valid_pe(sections: &[(SectionHeader, usize)]) -> Vec<u8> {
        let header_end = SEC_OFF + sections.len() * SECTION_HEADER_LEN;
        let max_raw_end = sections
            .iter()
            .map(|(s, _)| (s.pointer_to_raw_data as usize) + (s.size_of_raw_data as usize))
            .max()
            .unwrap_or(0);
        let total = header_end.max(max_raw_end).max(0x400);
        let mut buf = vec![0u8; total];

        write_u16(&mut buf, 0, DOS_MAGIC);
        write_u32(&mut buf, E_LFANEW_OFFSET, LFANEW as u32);
        buf[LFANEW..LFANEW + 4].copy_from_slice(&PE_SIGNATURE);

        write_u16(&mut buf, COFF_OFF, IMAGE_FILE_MACHINE_AMD64);
        write_u16(&mut buf, COFF_OFF + 2, sections.len() as u16);
        write_u16(&mut buf, COFF_OFF + 16, OPT_SIZE as u16);
        write_u16(&mut buf, COFF_OFF + 18, 0x0022);

        write_u16(&mut buf, OPT_OFF, PE32_PLUS_MAGIC);
        write_u32(&mut buf, OPT_OFF + 16, 0x1000);
        write_u64(&mut buf, OPT_OFF + 24, 0x0001_4000_0000);
        write_u32(&mut buf, OPT_OFF + 32, 0x1000);
        write_u32(&mut buf, OPT_OFF + 36, 0x200);
        write_u32(&mut buf, OPT_OFF + 56, 0x4000);
        write_u32(&mut buf, OPT_OFF + 60, 0x200);
        write_u16(&mut buf, OPT_OFF + 68, IMAGE_SUBSYSTEM_WINDOWS_CUI);
        write_u32(&mut buf, OPT_OFF + 108, NUM_DIRS as u32);

        for (idx, (sec, _)) in sections.iter().enumerate() {
            let off = SEC_OFF + idx * SECTION_HEADER_LEN;
            buf[off..off + 8].copy_from_slice(&sec.name);
            write_u32(&mut buf, off + 8, sec.virtual_size);
            write_u32(&mut buf, off + 12, sec.virtual_address);
            write_u32(&mut buf, off + 16, sec.size_of_raw_data);
            write_u32(&mut buf, off + 20, sec.pointer_to_raw_data);
            write_u32(&mut buf, off + 36, sec.characteristics);
        }

        buf
    }

    fn text_section() -> SectionHeader {
        SectionHeader {
            name: *b".text\0\0\0",
            virtual_size: 0x200,
            virtual_address: 0x1000,
            size_of_raw_data: 0x200,
            pointer_to_raw_data: 0x200,
            characteristics: IMAGE_SCN_MEM_EXECUTE | 0x4000_0020,
        }
    }

    fn bss_section() -> SectionHeader {
        SectionHeader {
            name: *b".bss\0\0\0\0",
            virtual_size: 0x1000,
            virtual_address: 0x2000,
            size_of_raw_data: 0,
            pointer_to_raw_data: 0,
            characteristics: 0xC000_0080,
        }
    }

    #[test]
    fn valid_console_pe_no_imports_and_bss() {
        let buf = build_valid_pe(&[(text_section(), 0), (bss_section(), 1)]);
        let hdr = Pe32PlusHeader::parse(&buf).expect("valid PE32+ should parse");
        assert_eq!(hdr.machine, IMAGE_FILE_MACHINE_AMD64);
        assert_eq!(hdr.subsystem, IMAGE_SUBSYSTEM_WINDOWS_CUI);
        assert_eq!(hdr.entry_point_rva, 0x1000);
        assert_eq!(hdr.number_of_sections, 2);
        assert_eq!(hdr.import_dir, None);
        let bss = hdr.section(1).expect("bss section present");
        assert!(bss.is_bss());
        assert!(!bss.is_executable());
    }

    #[test]
    fn reject_empty_and_truncated_dos_header() {
        assert_eq!(Pe32PlusHeader::parse(&[]), Err(PeError::BufferTooShort));
        let buf = build_valid_pe(&[(text_section(), 0)]);
        assert_eq!(
            Pe32PlusHeader::parse(&buf[..DOS_MIN_LEN - 1]),
            Err(PeError::BufferTooShort)
        );
    }

    #[test]
    fn reject_truncated_pe_signature_and_coff_header() {
        let buf = build_valid_pe(&[(text_section(), 0)]);
        assert_eq!(
            Pe32PlusHeader::parse(&buf[..LFANEW + 3]),
            Err(PeError::BufferTooShort)
        );
        assert_eq!(
            Pe32PlusHeader::parse(&buf[..COFF_OFF + COFF_HEADER_LEN - 1]),
            Err(PeError::BufferTooShort)
        );
    }

    #[test]
    fn reject_truncated_optional_header_and_section_entry() {
        let buf = build_valid_pe(&[(text_section(), 0)]);
        assert_eq!(
            Pe32PlusHeader::parse(&buf[..OPT_OFF + OPT_SIZE - 1]),
            Err(PeError::BufferTooShort)
        );
        assert_eq!(
            Pe32PlusHeader::parse(&buf[..SEC_OFF + SECTION_HEADER_LEN - 1]),
            Err(PeError::SectionTableOutOfBounds)
        );
    }

    #[test]
    fn reject_too_many_sections() {
        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u16(&mut buf, COFF_OFF + 2, (MAX_SECTIONS + 1) as u16);
        assert_eq!(Pe32PlusHeader::parse(&buf), Err(PeError::TooManySections));
    }

    #[test]
    fn reject_bad_magics_machine_and_subsystem() {
        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u16(&mut buf, 0, 0xDEAD);
        assert_eq!(Pe32PlusHeader::parse(&buf), Err(PeError::InvalidDosMagic));

        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        buf[LFANEW] = b'X';
        assert_eq!(
            Pe32PlusHeader::parse(&buf),
            Err(PeError::InvalidPeSignature)
        );

        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u16(&mut buf, COFF_OFF, 0x014C);
        assert_eq!(
            Pe32PlusHeader::parse(&buf),
            Err(PeError::UnsupportedMachine(0x014C))
        );

        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u16(&mut buf, OPT_OFF, 0x010B);
        assert_eq!(
            Pe32PlusHeader::parse(&buf),
            Err(PeError::InvalidOptionalMagic(0x010B))
        );

        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u16(&mut buf, OPT_OFF + 68, 2);
        assert_eq!(
            Pe32PlusHeader::parse(&buf),
            Err(PeError::UnsupportedSubsystem(2))
        );
    }

    #[test]
    fn reject_lfanew_too_small_and_overflow() {
        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u32(&mut buf, E_LFANEW_OFFSET, 0x20);
        assert_eq!(Pe32PlusHeader::parse(&buf), Err(PeError::InvalidLfanew));

        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u32(&mut buf, E_LFANEW_OFFSET, u32::MAX);
        assert_eq!(Pe32PlusHeader::parse(&buf), Err(PeError::BufferTooShort));
    }

    #[test]
    fn reject_data_directory_larger_than_optional_header() {
        let mut buf = build_valid_pe(&[(text_section(), 0)]);
        write_u32(&mut buf, OPT_OFF + 108, 32);
        assert_eq!(
            Pe32PlusHeader::parse(&buf),
            Err(PeError::DataDirectoryOutOfBounds)
        );
    }

    #[test]
    fn reject_section_raw_data_overflow_and_oob() {
        let mut bad = text_section();
        bad.pointer_to_raw_data = u32::MAX;
        bad.size_of_raw_data = 0x10;
        let header_end = SEC_OFF + SECTION_HEADER_LEN;
        let mut buf = vec![0u8; header_end.max(0x400)];
        write_u16(&mut buf, 0, DOS_MAGIC);
        write_u32(&mut buf, E_LFANEW_OFFSET, LFANEW as u32);
        buf[LFANEW..LFANEW + 4].copy_from_slice(&PE_SIGNATURE);
        write_u16(&mut buf, COFF_OFF, IMAGE_FILE_MACHINE_AMD64);
        write_u16(&mut buf, COFF_OFF + 2, 1);
        write_u16(&mut buf, COFF_OFF + 16, OPT_SIZE as u16);
        write_u16(&mut buf, OPT_OFF, PE32_PLUS_MAGIC);
        write_u32(&mut buf, OPT_OFF + 16, 0x1000);
        write_u16(&mut buf, OPT_OFF + 68, IMAGE_SUBSYSTEM_WINDOWS_CUI);
        write_u32(&mut buf, OPT_OFF + 108, NUM_DIRS as u32);
        buf[SEC_OFF..SEC_OFF + 8].copy_from_slice(&bad.name);
        write_u32(&mut buf, SEC_OFF + 8, bad.virtual_size);
        write_u32(&mut buf, SEC_OFF + 12, bad.virtual_address);
        write_u32(&mut buf, SEC_OFF + 16, bad.size_of_raw_data);
        write_u32(&mut buf, SEC_OFF + 20, bad.pointer_to_raw_data);
        write_u32(&mut buf, SEC_OFF + 36, bad.characteristics);
        assert_eq!(
            Pe32PlusHeader::parse(&buf),
            Err(PeError::SectionRawDataOutOfBounds)
        );
    }

    #[test]
    fn reject_section_overlap() {
        let mut overlap = bss_section();
        overlap.virtual_address = 0x1100;
        let buf = build_valid_pe(&[(text_section(), 0), (overlap, 1)]);
        assert_eq!(Pe32PlusHeader::parse(&buf), Err(PeError::SectionOverlap));
    }

    #[test]
    fn reject_entry_point_outside_executable_section() {
        let mut buf = build_valid_pe(&[(text_section(), 0), (bss_section(), 1)]);
        write_u32(&mut buf, OPT_OFF + 16, 0x2000);
        assert_eq!(
            Pe32PlusHeader::parse(&buf),
            Err(PeError::EntryPointNotInExecutableSection)
        );
    }

    fn stage8b_fixture() -> Vec<u8> {
        let mut buf = build_valid_pe(&[(text_section(), 0), (bss_section(), 1)]);
        write_u64(&mut buf, OPT_OFF + 24, USER_MIN_VA + IMAGE_BASE_ALIGNMENT);
        buf
    }

    fn set_directory(buf: &mut [u8], index: usize, virtual_address: u32, size: u32) {
        let off = OPT_OFF + PE32_PLUS_OPT_MIN_LEN + index * DATA_DIR_ENTRY_LEN;
        write_u32(buf, off, virtual_address);
        write_u32(buf, off + 4, size);
    }

    #[test]
    fn stage8b_accepts_strict_rx_and_rw_bss_fixture() {
        let buf = stage8b_fixture();
        assert!(Pe32PlusHeader::parse(&buf).is_ok());
        assert_eq!(validate_stage8b_layout(&buf), Ok(()));
    }

    #[test]
    fn stage8b_rejects_image_base_alignment_range_and_overflow() {
        let mut buf = stage8b_fixture();
        write_u64(&mut buf, OPT_OFF + 24, USER_MIN_VA + IMAGE_BASE_ALIGNMENT + 1);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::ImageBaseUnaligned)
        );

        for image_base in [USER_MIN_VA - IMAGE_BASE_ALIGNMENT, 0x1_4000_0000] {
            let mut buf = stage8b_fixture();
            write_u64(&mut buf, OPT_OFF + 24, image_base);
            assert_eq!(
                validate_stage8b_layout(&buf),
                Err(StrictLayoutError::ImageRangeOutsideUserSpace)
            );
        }

        let mut buf = stage8b_fixture();
        write_u64(&mut buf, OPT_OFF + 24, USER_MAX_VA - IMAGE_BASE_ALIGNMENT);
        write_u32(&mut buf, OPT_OFF + 56, 0x2_0000);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::ImageRangeOutsideUserSpace)
        );

        let mut buf = stage8b_fixture();
        write_u64(&mut buf, OPT_OFF + 24, 0xffff_ffff_ffff_0000);
        write_u32(&mut buf, OPT_OFF + 56, 0x2_0000);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::ArithmeticOverflow)
        );
    }

    #[test]
    fn stage8b_rejects_file_and_section_alignment_violations() {
        for alignment in [256, 768, 131_072] {
            let mut buf = stage8b_fixture();
            write_u32(&mut buf, OPT_OFF + 36, alignment);
            assert_eq!(
                validate_stage8b_layout(&buf),
                Err(StrictLayoutError::FileAlignmentInvalid)
            );
        }

        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 32, 8192);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SectionAlignmentInvalid)
        );
    }

    #[test]
    fn stage8b_rejects_size_of_headers_violations() {
        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 60, 0);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfHeadersZero)
        );

        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 60, 0x201);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfHeadersUnaligned)
        );

        let mut sections = [
            (text_section(), 0),
            (bss_section(), 1),
            (bss_section(), 2),
            (bss_section(), 3),
            (bss_section(), 4),
        ];
        for (index, (section, _)) in sections.iter_mut().enumerate().skip(1) {
            section.virtual_address = (index as u32 + 1) * 0x1000;
        }
        let mut buf = build_valid_pe(&sections);
        write_u64(&mut buf, OPT_OFF + 24, USER_MIN_VA + IMAGE_BASE_ALIGNMENT);
        write_u32(&mut buf, OPT_OFF + 56, 0x8000);
        write_u32(&mut buf, OPT_OFF + 60, 0x200);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfHeadersBeforeSectionTable)
        );

        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 60, 0x600);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfHeadersOutOfBounds)
        );

        let mut buf = stage8b_fixture();
        buf.resize(0x2000, 0);
        write_u32(&mut buf, OPT_OFF + 56, 0x1000);
        write_u32(&mut buf, OPT_OFF + 60, 0x1800);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfHeadersExceedsImage)
        );
    }

    #[test]
    fn stage8b_rejects_size_of_image_violations() {
        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 56, 0);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfImageZero)
        );

        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 56, 0x4001);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfImageUnaligned)
        );

        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 56, 0x2000);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::SizeOfImageTooSmall)
        );
    }

    #[test]
    fn stage8b_rejects_section_order_alignment_and_raw_overlap() {
        let mut reversed = build_valid_pe(&[(bss_section(), 1), (text_section(), 0)]);
        write_u64(&mut reversed, OPT_OFF + 24, USER_MIN_VA + IMAGE_BASE_ALIGNMENT);
        assert_eq!(
            validate_stage8b_layout(&reversed),
            Err(StrictLayoutError::SectionVirtualAddressNotAscending { index: 1 })
        );

        let mut unaligned = stage8b_fixture();
        write_u32(&mut unaligned, SEC_OFF + SECTION_HEADER_LEN + 12, 0x2100);
        assert_eq!(
            validate_stage8b_layout(&unaligned),
            Err(StrictLayoutError::SectionVirtualAddressUnaligned { index: 1 })
        );

        let mut raw_overlap = stage8b_fixture();
        let second = SEC_OFF + SECTION_HEADER_LEN;
        write_u32(&mut raw_overlap, second + 16, 0x100);
        write_u32(&mut raw_overlap, second + 20, 0x300);
        assert_eq!(
            validate_stage8b_layout(&raw_overlap),
            Err(StrictLayoutError::SectionRawDataOverlap {
                first: 0,
                second: 1
            })
        );

        let mut virtual_overlap = stage8b_fixture();
        write_u32(
            &mut virtual_overlap,
            SEC_OFF + SECTION_HEADER_LEN + 12,
            0x1100,
        );
        assert_eq!(
            validate_stage8b_layout(&virtual_overlap),
            Err(StrictLayoutError::Parse(PeError::SectionOverlap))
        );
    }

    #[test]
    fn stage8b_rejects_rwx_and_invalid_section_permissions() {
        let mut rwx = stage8b_fixture();
        write_u32(
            &mut rwx,
            SEC_OFF + 36,
            IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE | 0x20,
        );
        assert_eq!(
            validate_stage8b_layout(&rwx),
            Err(StrictLayoutError::WritableExecutableSection { index: 0 })
        );

        let mut no_read = stage8b_fixture();
        write_u32(&mut no_read, SEC_OFF + 36, IMAGE_SCN_MEM_EXECUTE | 0x20);
        assert_eq!(
            validate_stage8b_layout(&no_read),
            Err(StrictLayoutError::InvalidSectionPermissions { index: 0 })
        );
    }

    #[test]
    fn stage8b_rejects_import_reloc_tls_and_half_zero_directories() {
        for index in [1usize, 5usize, 9usize] {
            for (virtual_address, size) in [(0x3000, 8), (0x3000, 0), (0, 8)] {
                let mut buf = stage8b_fixture();
                set_directory(&mut buf, index, virtual_address, size);
                assert_eq!(
                    validate_stage8b_layout(&buf),
                    Err(StrictLayoutError::DataDirectoryNotEmpty { index })
                );
            }
        }

        let mut missing_tls_entry = stage8b_fixture();
        write_u32(&mut missing_tls_entry, OPT_OFF + 108, 9);
        assert_eq!(
            validate_stage8b_layout(&missing_tls_entry),
            Err(StrictLayoutError::DataDirectoryCountTooSmall)
        );
    }

    #[test]
    fn stage8b_entry_point_must_remain_in_valid_rx_section() {
        let mut buf = stage8b_fixture();
        write_u32(&mut buf, OPT_OFF + 16, 0x2000);
        assert_eq!(
            validate_stage8b_layout(&buf),
            Err(StrictLayoutError::Parse(
                PeError::EntryPointNotInExecutableSection
            ))
        );
    }

}
