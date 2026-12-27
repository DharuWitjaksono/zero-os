//! Pure, zero-allocation 4 KiB mapping plan for ZERO OS Stage 8b-2.
//!
//! Converts an image validated by [`crate::validate_stage8b_layout`] into a
//! deterministic sequence of 4 KiB page-mapping descriptors without any
//! `unsafe`, allocator, PMM/VMM dependency, or physical addresses.
//!
//! PE headers are intentionally **not** mapped in this profile; only validated
//! sections are emitted, and gaps between `ImageBase` and the first section or
//! between sections remain unmapped.

use crate::{
    validate_stage8b_layout, Pe32PlusHeader, StrictLayoutError, IMAGE_SCN_MEM_EXECUTE,
    IMAGE_SCN_MEM_READ, IMAGE_SCN_MEM_WRITE, USER_MAX_VA, USER_MIN_VA,
};

pub const PAGE_SIZE_4K: usize = 4096;
pub const PAGE_SIZE_4K_U64: u64 = 4096;

/// Exact W^X page permissions permitted by the Stage 8b profile.
///
/// `RWX` is intentionally unrepresentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagePermissions {
    Rx,
    RoNx,
    RwNx,
}

/// Source byte policy for a single zero-initialized 4 KiB target frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageSource {
    /// Leave the entire zero-initialized 4 KiB frame filled with zeros.
    ZeroFill,
    /// Copy `buf[offset..offset + len]` to offset `0` of the zero-initialized
    /// 4 KiB frame; bytes `[len..4096)` remain zero.
    RawCopy { offset: usize, len: usize },
}

/// Deterministic descriptor for a single 4 KiB virtual page mapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageMapping {
    pub va: u64,
    pub permissions: PagePermissions,
    pub source: PageSource,
    pub section_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MappingPlanError {
    Layout(StrictLayoutError),
    ArithmeticOverflow,
    PageVaOutOfUserRange,
    SourceOutOfBounds,
    ZeroVirtualSizeWithRawData { section_index: usize },
    EntryPointPageNotRx,
}

/// Validated, immutable, zero-allocation mapping plan for a Stage 8b PE32+ image.
#[derive(Debug, Clone, Copy)]
pub struct MappingPlan<'a> {
    header: Pe32PlusHeader<'a>,
    buf_len: usize,
    entry_point_va: u64,
}

impl<'a> MappingPlan<'a> {
    /// Validate `buf` against Stage 8b-1 rules and build a verified 4 KiB plan.
    ///
    /// Every emitted page descriptor is checked upfront with checked arithmetic
    /// so iterating [`Self::pages`] is guaranteed deterministic and infallible.
    pub fn build(buf: &'a [u8]) -> Result<Self, MappingPlanError> {
        validate_stage8b_layout(buf).map_err(|e| match e {
            StrictLayoutError::ZeroVirtualSizeWithRawData { index } => {
                MappingPlanError::ZeroVirtualSizeWithRawData {
                    section_index: index,
                }
            }
            other => MappingPlanError::Layout(other),
        })?;
        let header = Pe32PlusHeader::parse(buf)
            .map_err(|e| MappingPlanError::Layout(StrictLayoutError::Parse(e)))?;

        let entry_point_va = header
            .image_base
            .checked_add(u64::from(header.entry_point_rva))
            .ok_or(MappingPlanError::ArithmeticOverflow)?;

        let plan = Self {
            header,
            buf_len: buf.len(),
            entry_point_va,
        };

        let mut entry_page_rx = false;
        let mut cursor = PageMappingCursor::new(plan);
        while let Some(res) = cursor.next_checked() {
            let page = res?;
            let page_end = page
                .va
                .checked_add(PAGE_SIZE_4K_U64)
                .ok_or(MappingPlanError::ArithmeticOverflow)?;
            if page.permissions == PagePermissions::Rx
                && entry_point_va >= page.va
                && entry_point_va < page_end
            {
                let section =
                    plan.header
                        .section(page.section_index)
                        .ok_or(MappingPlanError::Layout(StrictLayoutError::Parse(
                            crate::PeError::SectionTableOutOfBounds,
                        )))?;
                let sec_va = plan
                    .header
                    .image_base
                    .checked_add(u64::from(section.virtual_address))
                    .ok_or(MappingPlanError::ArithmeticOverflow)?;
                let sec_virtual_end = sec_va
                    .checked_add(u64::from(section.virtual_size))
                    .ok_or(MappingPlanError::ArithmeticOverflow)?;
                if entry_point_va >= sec_va && entry_point_va < sec_virtual_end {
                    entry_page_rx = true;
                }
            }
        }

        if !entry_page_rx {
            return Err(MappingPlanError::EntryPointPageNotRx);
        }

        Ok(plan)
    }

    pub fn image_base(&self) -> u64 {
        self.header.image_base
    }

    pub fn entry_point_va(&self) -> u64 {
        self.entry_point_va
    }

    pub fn section_count(&self) -> usize {
        self.header.number_of_sections as usize
    }

    /// Iterate deterministically over every 4 KiB page mapping in ascending VA order.
    pub fn pages(&self) -> PageMappingIter<'a> {
        PageMappingIter {
            cursor: PageMappingCursor::new(*self),
        }
    }
}

/// Pure iterator over validated [`PageMapping`] entries.
#[derive(Debug, Clone, Copy)]
pub struct PageMappingIter<'a> {
    cursor: PageMappingCursor<'a>,
}

impl<'a> Iterator for PageMappingIter<'a> {
    type Item = PageMapping;

    fn next(&mut self) -> Option<Self::Item> {
        match self.cursor.next_checked() {
            Some(Ok(page)) => Some(page),
            // MappingPlan::build pre-validates every page descriptor.
            Some(Err(_)) | None => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct PageMappingCursor<'a> {
    plan: MappingPlan<'a>,
    section_index: usize,
    page_index: usize,
}

impl<'a> PageMappingCursor<'a> {
    fn new(plan: MappingPlan<'a>) -> Self {
        Self {
            plan,
            section_index: 0,
            page_index: 0,
        }
    }

    fn next_checked(&mut self) -> Option<Result<PageMapping, MappingPlanError>> {
        let count = self.plan.header.number_of_sections as usize;
        while self.section_index < count {
            let section_index = self.section_index;
            let section = match self.plan.header.section(section_index) {
                Some(s) => s,
                None => {
                    return Some(Err(MappingPlanError::Layout(StrictLayoutError::Parse(
                        crate::PeError::SectionTableOutOfBounds,
                    ))))
                }
            };

            // F-01: fail closed when VirtualSize is zero but raw bytes exist,
            // because clamping copy length to VirtualSize would silently drop
            // the entire raw section payload and emit ZeroFill pages instead.
            if section.virtual_size == 0 && section.size_of_raw_data > 0 {
                return Some(Err(MappingPlanError::ZeroVirtualSizeWithRawData {
                    section_index,
                }));
            }

            let virtual_span = section.virtual_size.max(section.size_of_raw_data) as usize;
            if virtual_span == 0 {
                self.section_index += 1;
                self.page_index = 0;
                continue;
            }

            let page_count = match virtual_span
                .checked_add(PAGE_SIZE_4K - 1)
                .map(|v| v / PAGE_SIZE_4K)
            {
                Some(c) => c,
                None => return Some(Err(MappingPlanError::ArithmeticOverflow)),
            };

            if self.page_index >= page_count {
                self.section_index += 1;
                self.page_index = 0;
                continue;
            }

            let permissions = match derive_page_permissions(section.characteristics, section_index)
            {
                Ok(p) => p,
                Err(e) => return Some(Err(e)),
            };

            let page_offset_in_sec = match self.page_index.checked_mul(PAGE_SIZE_4K) {
                Some(off) => off,
                None => return Some(Err(MappingPlanError::ArithmeticOverflow)),
            };

            let va = match self
                .plan
                .header
                .image_base
                .checked_add(u64::from(section.virtual_address))
                .and_then(|base| base.checked_add(page_offset_in_sec as u64))
            {
                Some(v) => v,
                None => return Some(Err(MappingPlanError::ArithmeticOverflow)),
            };

            let va_end = match va.checked_add(PAGE_SIZE_4K_U64) {
                Some(end) => end,
                None => return Some(Err(MappingPlanError::ArithmeticOverflow)),
            };
            if (va % PAGE_SIZE_4K_U64) != 0 || va < USER_MIN_VA || va_end > USER_MAX_VA {
                return Some(Err(MappingPlanError::PageVaOutOfUserRange));
            }

            // Clamp copy length to virtual_size so raw section padding never leaks.
            let copy_total = section.size_of_raw_data.min(section.virtual_size) as usize;
            let source = if page_offset_in_sec < copy_total {
                let remaining = copy_total - page_offset_in_sec;
                let len = remaining.min(PAGE_SIZE_4K);
                let offset =
                    match (section.pointer_to_raw_data as usize).checked_add(page_offset_in_sec) {
                        Some(off) => off,
                        None => return Some(Err(MappingPlanError::ArithmeticOverflow)),
                    };
                let end = match offset.checked_add(len) {
                    Some(e) => e,
                    None => return Some(Err(MappingPlanError::ArithmeticOverflow)),
                };
                if end > self.plan.buf_len {
                    return Some(Err(MappingPlanError::SourceOutOfBounds));
                }
                PageSource::RawCopy { offset, len }
            } else {
                PageSource::ZeroFill
            };

            self.page_index += 1;
            return Some(Ok(PageMapping {
                va,
                permissions,
                source,
                section_index,
            }));
        }

        None
    }
}

fn derive_page_permissions(
    characteristics: u32,
    section_index: usize,
) -> Result<PagePermissions, MappingPlanError> {
    let bits = characteristics & (IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE);
    if (bits & (IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE))
        == (IMAGE_SCN_MEM_WRITE | IMAGE_SCN_MEM_EXECUTE)
    {
        return Err(MappingPlanError::Layout(
            StrictLayoutError::WritableExecutableSection {
                index: section_index,
            },
        ));
    }

    const RX: u32 = IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE;
    const RO: u32 = IMAGE_SCN_MEM_READ;
    const RW: u32 = IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE;

    match bits {
        RX => Ok(PagePermissions::Rx),
        RO => Ok(PagePermissions::RoNx),
        RW => Ok(PagePermissions::RwNx),
        _ => Err(MappingPlanError::Layout(
            StrictLayoutError::InvalidSectionPermissions {
                index: section_index,
            },
        )),
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use crate::{
        SectionHeader, COFF_HEADER_LEN, DATA_DIR_ENTRY_LEN, DOS_MAGIC, E_LFANEW_OFFSET,
        IMAGE_BASE_ALIGNMENT, IMAGE_FILE_MACHINE_AMD64, IMAGE_SUBSYSTEM_WINDOWS_CUI,
        PE32_PLUS_MAGIC, PE32_PLUS_OPT_MIN_LEN, PE_SIGNATURE, SECTION_HEADER_LEN,
    };
    use std::vec;
    use std::vec::Vec;

    const LFANEW: usize = 0x40;
    const COFF_OFF: usize = LFANEW + 4;
    const OPT_OFF: usize = COFF_OFF + COFF_HEADER_LEN;
    const NUM_DIRS: usize = 16;
    const OPT_SIZE: usize = PE32_PLUS_OPT_MIN_LEN + NUM_DIRS * DATA_DIR_ENTRY_LEN;
    const SEC_OFF: usize = OPT_OFF + OPT_SIZE;
    const FIXTURE_BASE: u64 = USER_MIN_VA + IMAGE_BASE_ALIGNMENT;

    fn write_u16(buf: &mut [u8], off: usize, v: u16) {
        buf[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn write_u32(buf: &mut [u8], off: usize, v: u32) {
        buf[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn write_u64(buf: &mut [u8], off: usize, v: u64) {
        buf[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    fn build_pe(sections: &[SectionHeader], size_of_image: u32, entry_rva: u32) -> Vec<u8> {
        let header_end = SEC_OFF + sections.len() * SECTION_HEADER_LEN;
        let size_of_headers = (header_end.div_ceil(512) * 512).max(512);
        let max_raw_end = sections
            .iter()
            .filter(|s| s.size_of_raw_data > 0)
            .map(|s| (s.pointer_to_raw_data as usize) + (s.size_of_raw_data as usize))
            .max()
            .unwrap_or(0);
        let total = size_of_headers.max(max_raw_end);
        let mut buf = vec![0u8; total];

        write_u16(&mut buf, 0, DOS_MAGIC);
        write_u32(&mut buf, E_LFANEW_OFFSET, LFANEW as u32);
        buf[LFANEW..LFANEW + 4].copy_from_slice(&PE_SIGNATURE);

        write_u16(&mut buf, COFF_OFF, IMAGE_FILE_MACHINE_AMD64);
        write_u16(&mut buf, COFF_OFF + 2, sections.len() as u16);
        write_u16(&mut buf, COFF_OFF + 16, OPT_SIZE as u16);
        write_u16(&mut buf, COFF_OFF + 18, 0x0022);

        write_u16(&mut buf, OPT_OFF, PE32_PLUS_MAGIC);
        write_u32(&mut buf, OPT_OFF + 16, entry_rva);
        write_u64(&mut buf, OPT_OFF + 24, FIXTURE_BASE);
        write_u32(&mut buf, OPT_OFF + 32, 4096);
        write_u32(&mut buf, OPT_OFF + 36, 512);
        write_u32(&mut buf, OPT_OFF + 56, size_of_image);
        write_u32(&mut buf, OPT_OFF + 60, size_of_headers as u32);
        write_u16(&mut buf, OPT_OFF + 68, IMAGE_SUBSYSTEM_WINDOWS_CUI);
        write_u32(&mut buf, OPT_OFF + 108, NUM_DIRS as u32);

        for (idx, sec) in sections.iter().enumerate() {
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

    #[test]
    fn mapping_plan_rx_ro_rw_bss_with_unmapped_gap() {
        let sections = [
            // .text: 2 pages (0x1000..0x3000), raw 0x1200 -> page 0 full, page 1 partial
            SectionHeader {
                name: *b".text\0\0\0",
                virtual_size: 0x1200,
                virtual_address: 0x1000,
                size_of_raw_data: 0x1200,
                pointer_to_raw_data: 0x200,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
            },
            // Unmapped gap at 0x3000..0x4000
            // .rdata: 1 page (0x4000..0x5000), RO+NX
            SectionHeader {
                name: *b".rdata\0\0",
                virtual_size: 0x300,
                virtual_address: 0x4000,
                size_of_raw_data: 0x300,
                pointer_to_raw_data: 0x1400,
                characteristics: IMAGE_SCN_MEM_READ | 0x40,
            },
            // .data: 1 raw page + 1 BSS page (0x5000..0x7000), RW+NX
            SectionHeader {
                name: *b".data\0\0\0",
                virtual_size: 0x1500,
                virtual_address: 0x5000,
                size_of_raw_data: 0x400,
                pointer_to_raw_data: 0x1800,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | 0x40,
            },
        ];

        let buf = build_pe(&sections, 0x7000, 0x1010);
        let plan = MappingPlan::build(&buf).expect("valid Stage 8b plan");
        assert_eq!(plan.image_base(), FIXTURE_BASE);
        assert_eq!(plan.entry_point_va(), FIXTURE_BASE + 0x1010);
        assert_eq!(plan.section_count(), 3);

        let pages: Vec<PageMapping> = plan.pages().collect();
        let expected = vec![
            PageMapping {
                va: FIXTURE_BASE + 0x1000,
                permissions: PagePermissions::Rx,
                source: PageSource::RawCopy {
                    offset: 0x200,
                    len: 0x1000,
                },
                section_index: 0,
            },
            PageMapping {
                va: FIXTURE_BASE + 0x2000,
                permissions: PagePermissions::Rx,
                source: PageSource::RawCopy {
                    offset: 0x1200,
                    len: 0x200,
                },
                section_index: 0,
            },
            PageMapping {
                va: FIXTURE_BASE + 0x4000,
                permissions: PagePermissions::RoNx,
                source: PageSource::RawCopy {
                    offset: 0x1400,
                    len: 0x300,
                },
                section_index: 1,
            },
            PageMapping {
                va: FIXTURE_BASE + 0x5000,
                permissions: PagePermissions::RwNx,
                source: PageSource::RawCopy {
                    offset: 0x1800,
                    len: 0x400,
                },
                section_index: 2,
            },
            PageMapping {
                va: FIXTURE_BASE + 0x6000,
                permissions: PagePermissions::RwNx,
                source: PageSource::ZeroFill,
                section_index: 2,
            },
        ];
        assert_eq!(pages, expected);
    }

    #[test]
    fn mapping_plan_partial_raw_page_transitions_to_bss_zero_fill() {
        let sections = [SectionHeader {
            name: *b".text\0\0\0",
            virtual_size: 0x2800,
            virtual_address: 0x1000,
            size_of_raw_data: 0x1200,
            pointer_to_raw_data: 0x200,
            characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
        }];
        let buf = build_pe(&sections, 0x4000, 0x1000);
        let plan = MappingPlan::build(&buf).expect("valid plan");
        let pages: Vec<PageMapping> = plan.pages().collect();
        assert_eq!(
            pages,
            vec![
                PageMapping {
                    va: FIXTURE_BASE + 0x1000,
                    permissions: PagePermissions::Rx,
                    source: PageSource::RawCopy {
                        offset: 0x200,
                        len: 0x1000,
                    },
                    section_index: 0,
                },
                PageMapping {
                    va: FIXTURE_BASE + 0x2000,
                    permissions: PagePermissions::Rx,
                    source: PageSource::RawCopy {
                        offset: 0x1200,
                        len: 0x200,
                    },
                    section_index: 0,
                },
                PageMapping {
                    va: FIXTURE_BASE + 0x3000,
                    permissions: PagePermissions::Rx,
                    source: PageSource::ZeroFill,
                    section_index: 0,
                },
            ]
        );
    }

    #[test]
    fn mapping_plan_clamps_raw_copy_to_virtual_size_without_leaking_padding() {
        let sections = [SectionHeader {
            name: *b".text\0\0\0",
            virtual_size: 0x1200,
            virtual_address: 0x1000,
            size_of_raw_data: 0x2000,
            pointer_to_raw_data: 0x200,
            characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
        }];
        let buf = build_pe(&sections, 0x3000, 0x1000);
        let plan = MappingPlan::build(&buf).expect("valid plan");
        let pages: Vec<PageMapping> = plan.pages().collect();
        assert_eq!(
            pages,
            vec![
                PageMapping {
                    va: FIXTURE_BASE + 0x1000,
                    permissions: PagePermissions::Rx,
                    source: PageSource::RawCopy {
                        offset: 0x200,
                        len: 0x1000,
                    },
                    section_index: 0,
                },
                PageMapping {
                    va: FIXTURE_BASE + 0x2000,
                    permissions: PagePermissions::Rx,
                    source: PageSource::RawCopy {
                        offset: 0x1200,
                        len: 0x200,
                    },
                    section_index: 0,
                },
            ]
        );
    }

    #[test]
    fn mapping_plan_pure_bss_emits_only_zero_fill_pages() {
        let sections = [
            SectionHeader {
                name: *b".text\0\0\0",
                virtual_size: 0x200,
                virtual_address: 0x1000,
                size_of_raw_data: 0x200,
                pointer_to_raw_data: 0x200,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
            },
            SectionHeader {
                name: *b".bss\0\0\0\0",
                virtual_size: 0x2500,
                virtual_address: 0x2000,
                size_of_raw_data: 0,
                pointer_to_raw_data: 0,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | 0x80,
            },
        ];
        let buf = build_pe(&sections, 0x5000, 0x1000);
        let plan = MappingPlan::build(&buf).expect("valid plan");
        let bss_pages: Vec<PageMapping> = plan.pages().filter(|p| p.section_index == 1).collect();
        assert_eq!(
            bss_pages,
            vec![
                PageMapping {
                    va: FIXTURE_BASE + 0x2000,
                    permissions: PagePermissions::RwNx,
                    source: PageSource::ZeroFill,
                    section_index: 1,
                },
                PageMapping {
                    va: FIXTURE_BASE + 0x3000,
                    permissions: PagePermissions::RwNx,
                    source: PageSource::ZeroFill,
                    section_index: 1,
                },
                PageMapping {
                    va: FIXTURE_BASE + 0x4000,
                    permissions: PagePermissions::RwNx,
                    source: PageSource::ZeroFill,
                    section_index: 1,
                },
            ]
        );
    }

    #[test]
    fn mapping_plan_rejects_invalid_entry_point_and_rwx_section() {
        let sections = [
            SectionHeader {
                name: *b".text\0\0\0",
                virtual_size: 0x200,
                virtual_address: 0x1000,
                size_of_raw_data: 0x200,
                pointer_to_raw_data: 0x200,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
            },
            SectionHeader {
                name: *b".data\0\0\0",
                virtual_size: 0x1000,
                virtual_address: 0x2000,
                size_of_raw_data: 0,
                pointer_to_raw_data: 0,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | 0x80,
            },
        ];
        let bad_ep = build_pe(&sections, 0x3000, 0x2000);
        assert_eq!(
            MappingPlan::build(&bad_ep).unwrap_err(),
            MappingPlanError::Layout(StrictLayoutError::Parse(
                crate::PeError::EntryPointNotInExecutableSection
            ))
        );

        let rwx_sections = [SectionHeader {
            name: *b".text\0\0\0",
            virtual_size: 0x200,
            virtual_address: 0x1000,
            size_of_raw_data: 0x200,
            pointer_to_raw_data: 0x200,
            characteristics: IMAGE_SCN_MEM_READ
                | IMAGE_SCN_MEM_WRITE
                | IMAGE_SCN_MEM_EXECUTE
                | 0x20,
        }];
        let bad_rwx = build_pe(&rwx_sections, 0x2000, 0x1000);
        assert_eq!(
            MappingPlan::build(&bad_rwx).unwrap_err(),
            MappingPlanError::Layout(StrictLayoutError::WritableExecutableSection { index: 0 })
        );
    }

    #[test]
    fn mapping_plan_is_deterministic_across_repeated_iterations() {
        let sections = [
            SectionHeader {
                name: *b".text\0\0\0",
                virtual_size: 0x1100,
                virtual_address: 0x1000,
                size_of_raw_data: 0x1100,
                pointer_to_raw_data: 0x200,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
            },
            SectionHeader {
                name: *b".bss\0\0\0\0",
                virtual_size: 0x1000,
                virtual_address: 0x3000,
                size_of_raw_data: 0,
                pointer_to_raw_data: 0,
                characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE | 0x80,
            },
        ];
        let buf = build_pe(&sections, 0x4000, 0x1000);
        let plan = MappingPlan::build(&buf).expect("valid plan");
        let first: Vec<PageMapping> = plan.pages().collect();
        let second: Vec<PageMapping> = plan.pages().collect();
        assert_eq!(first, second);
    }

    #[test]
    fn mapping_plan_rejects_zero_virtual_size_with_raw_data() {
        let sections = [SectionHeader {
            name: *b".text\0\0\0",
            virtual_size: 0,
            virtual_address: 0x1000,
            size_of_raw_data: 0x200,
            pointer_to_raw_data: 0x200,
            characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
        }];
        let buf = build_pe(&sections, 0x2000, 0x1000);
        assert_eq!(
            MappingPlan::build(&buf).unwrap_err(),
            MappingPlanError::ZeroVirtualSizeWithRawData { section_index: 0 }
        );
    }

    #[test]
    fn mapping_plan_rejects_entry_point_in_clamped_raw_padding() {
        let sections = [SectionHeader {
            name: *b".text\0\0\0",
            virtual_size: 0x200,
            virtual_address: 0x1000,
            size_of_raw_data: 0x1000,
            pointer_to_raw_data: 0x200,
            characteristics: IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_EXECUTE | 0x20,
        }];
        // Entry point 0x1200 is inside size_of_raw_data (0x1000..0x2000) but
        // outside virtual_size (0x1000..0x1200), so it lands in zeroed padding.
        let buf = build_pe(&sections, 0x2000, 0x1200);
        assert_eq!(
            MappingPlan::build(&buf).unwrap_err(),
            MappingPlanError::EntryPointPageNotRx
        );
    }
}
