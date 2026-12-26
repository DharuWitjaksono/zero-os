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
}
