#![cfg_attr(not(test), no_std)]

use core::mem::size_of;

pub const PT_LOAD: u32 = 1;
pub const PF_X: u32 = 1;
pub const PF_W: u32 = 2;
pub const PF_R: u32 = 4;
const PF_MASK: u32 = PF_R | PF_W | PF_X;
pub const ELF_MAGIC: [u8; 4] = [0x7F, b'E', b'L', b'F'];
pub const ELFCLASS64: u8 = 2;
pub const ELFDATA2LSB: u8 = 1;
pub const ET_EXEC: u16 = 2;
pub const EM_X86_64: u16 = 0x3E;

pub const MIN_KERNEL_VADDR: u64 = 0x10_0000; // 1 MiB floor
pub const MAX_KERNEL_VADDR: u64 = 0x4000_0000; // 1 GiB ceiling for identity-mapped RG-01
pub const MAX_KERNEL_ALLOC_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB cap
pub const MAX_PHDRS: u16 = 64;
pub const MAX_LOAD_SEGMENTS: usize = 16;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elf64Ehdr {
    pub e_ident: [u8; 16],
    pub e_type: u16,
    pub e_machine: u16,
    pub e_version: u32,
    pub e_entry: u64,
    pub e_phoff: u64,
    pub e_shoff: u64,
    pub e_flags: u32,
    pub e_ehsize: u16,
    pub e_phentsize: u16,
    pub e_phnum: u16,
    pub e_shentsize: u16,
    pub e_shnum: u16,
    pub e_shstrndx: u16,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Elf64Phdr {
    pub p_type: u32,
    pub p_flags: u32,
    pub p_offset: u64,
    pub p_vaddr: u64,
    pub p_paddr: u64,
    pub p_filesz: u64,
    pub p_memsz: u64,
    pub p_align: u64,
}

/// Read a value of type `T` from `bytes` starting at `offset` using an unaligned read.
///
/// # Safety
/// The caller must guarantee that any byte sequence of length `size_of::<T>()` at
/// `bytes[offset..offset + size_of::<T>()]` is a valid bit representation for `T`.
pub unsafe fn read_struct_unaligned<T: Copy>(bytes: &[u8], offset: usize) -> Option<T> {
    let end = offset.checked_add(size_of::<T>())?;
    let slice = bytes.get(offset..end)?;
    Some((slice.as_ptr() as *const T).read_unaligned())
}

fn align_up_page(val: u64) -> Option<u64> {
    val.checked_add(4095).map(|v| v & !0xFFF)
}

pub fn validate_elf(elf_bytes: &[u8]) -> Result<Elf64Ehdr, &'static str> {
    // SAFETY: `Elf64Ehdr` is a `#[repr(C)]` struct containing only plain integer/byte-array
    // fields, so every bit pattern is valid.
    let ehdr: Elf64Ehdr =
        unsafe { read_struct_unaligned(elf_bytes, 0) }.ok_or("ERR: ELF64 header truncated")?;

    if ehdr.e_ident[0..4] != ELF_MAGIC {
        return Err("ERR: Invalid ELF64 magic");
    }
    if ehdr.e_ident[4] != ELFCLASS64 || ehdr.e_ident[5] != ELFDATA2LSB || ehdr.e_ident[6] != 1 {
        return Err("ERR: Unsupported ELF class, endianness, or version");
    }
    if ehdr.e_ehsize as usize != size_of::<Elf64Ehdr>() {
        return Err("ERR: Invalid ELF64 e_ehsize");
    }
    if ehdr.e_type != ET_EXEC || ehdr.e_machine != EM_X86_64 || ehdr.e_version != 1 {
        return Err("ERR: Unsupported ELF type or machine");
    }
    if ehdr.e_phentsize as usize != size_of::<Elf64Phdr>()
        || ehdr.e_phnum == 0
        || ehdr.e_phnum > MAX_PHDRS
    {
        return Err("ERR: Invalid ELF program header table");
    }

    let ph_off =
        usize::try_from(ehdr.e_phoff).map_err(|_| "ERR: Program header offset overflow")?;
    if ph_off < ehdr.e_ehsize as usize {
        return Err("ERR: Program header table overlaps ELF header");
    }
    let ph_total = (ehdr.e_phentsize as usize)
        .checked_mul(ehdr.e_phnum as usize)
        .ok_or("ERR: Program header size overflow")?;
    let ph_end = ph_off
        .checked_add(ph_total)
        .ok_or("ERR: Program header offset overflow")?;
    if (ph_off & 7) != 0 {
        return Err("ERR: Program header table alignment invalid");
    }
    if ph_end > elf_bytes.len() {
        return Err("ERR: Program headers out of bounds");
    }

    let mut entry_in_exec_segment = false;
    let mut ranges: [(u64, u64); MAX_LOAD_SEGMENTS] = [(0, 0); MAX_LOAD_SEGMENTS];
    let mut load_count = 0usize;
    let mut total_alloc_bytes = 0u64;

    for i in 0..(ehdr.e_phnum as usize) {
        let off = ph_off + i * (ehdr.e_phentsize as usize);
        // SAFETY: `Elf64Phdr` is a `#[repr(C)]` struct containing only plain integer fields,
        // so every bit pattern is valid.
        let phdr: Elf64Phdr =
            unsafe { read_struct_unaligned(elf_bytes, off) }.ok_or("ERR: Truncated PHDR")?;
        if phdr.p_type != PT_LOAD {
            continue;
        }
        if (phdr.p_flags & !PF_MASK) != 0 || (phdr.p_flags & PF_R) == 0 {
            return Err("ERR: ELF PT_LOAD has unsupported permission flags");
        }
        if (phdr.p_flags & (PF_W | PF_X)) == (PF_W | PF_X) {
            return Err("ERR: ELF PT_LOAD violates W^X");
        }
        if load_count >= MAX_LOAD_SEGMENTS {
            return Err("ERR: Too many PT_LOAD segments");
        }
        if phdr.p_memsz == 0 {
            return Err("ERR: ELF PT_LOAD has zero p_memsz");
        }
        if phdr.p_filesz > phdr.p_memsz {
            return Err("ERR: ELF p_filesz > p_memsz");
        }
        let seg_file_off =
            usize::try_from(phdr.p_offset).map_err(|_| "ERR: ELF segment file offset overflow")?;
        let seg_filesz =
            usize::try_from(phdr.p_filesz).map_err(|_| "ERR: ELF segment file size overflow")?;
        let file_end = seg_file_off
            .checked_add(seg_filesz)
            .ok_or("ERR: ELF segment file offset overflow")?;
        if file_end > elf_bytes.len() {
            return Err("ERR: ELF segment exceeds file bounds");
        }
        if phdr.p_vaddr < MIN_KERNEL_VADDR || (phdr.p_vaddr & 0xFFF) != 0 {
            return Err("ERR: ELF segment address invalid or unaligned");
        }
        if phdr.p_align > 1
            && (!phdr.p_align.is_power_of_two()
                || (phdr.p_vaddr % phdr.p_align) != (phdr.p_offset % phdr.p_align))
        {
            return Err("ERR: ELF segment alignment mismatch");
        }

        let vaddr_end = phdr
            .p_vaddr
            .checked_add(phdr.p_memsz)
            .ok_or("ERR: ELF virtual address overflow")?;
        let page_end = align_up_page(vaddr_end).ok_or("ERR: ELF page alignment overflow")?;
        if page_end > MAX_KERNEL_VADDR {
            return Err("ERR: ELF segment exceeds supported address range");
        }

        let seg_alloc = page_end - phdr.p_vaddr;
        total_alloc_bytes = total_alloc_bytes
            .checked_add(seg_alloc)
            .ok_or("ERR: ELF total allocation overflow")?;
        if total_alloc_bytes > MAX_KERNEL_ALLOC_BYTES {
            return Err("ERR: ELF exceeds maximum kernel allocation");
        }

        for &(prev_start, prev_end) in &ranges[..load_count] {
            if phdr.p_vaddr < prev_end && page_end > prev_start {
                return Err("ERR: Overlapping ELF PT_LOAD segments");
            }
        }
        ranges[load_count] = (phdr.p_vaddr, page_end);
        load_count += 1;

        let file_vaddr_end = phdr
            .p_vaddr
            .checked_add(phdr.p_filesz)
            .ok_or("ERR: ELF virtual address overflow")?;
        if (phdr.p_flags & PF_X) != 0
            && ehdr.e_entry >= phdr.p_vaddr
            && ehdr.e_entry < file_vaddr_end
        {
            entry_in_exec_segment = true;
        }
    }

    if load_count == 0 || !entry_in_exec_segment {
        return Err("ERR: ELF entry point not in executable PT_LOAD");
    }

    Ok(ehdr)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_valid_image() -> Vec<u8> {
        let mut buf = vec![0u8; 4096];
        let ehdr = Elf64Ehdr {
            e_ident: [
                0x7F,
                b'E',
                b'L',
                b'F',
                ELFCLASS64,
                ELFDATA2LSB,
                1,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
            ],
            e_type: ET_EXEC,
            e_machine: EM_X86_64,
            e_version: 1,
            e_entry: 0x20_0000,
            e_phoff: 64,
            e_shoff: 0,
            e_flags: 0,
            e_ehsize: size_of::<Elf64Ehdr>() as u16,
            e_phentsize: size_of::<Elf64Phdr>() as u16,
            e_phnum: 1,
            e_shentsize: 0,
            e_shnum: 0,
            e_shstrndx: 0,
        };
        let phdr = Elf64Phdr {
            p_type: PT_LOAD,
            p_flags: PF_X,
            p_offset: 0,
            p_vaddr: 0x20_0000,
            p_paddr: 0x20_0000,
            p_filesz: 512,
            p_memsz: 4096,
            p_align: 4096,
        };
        unsafe {
            core::ptr::copy_nonoverlapping(
                &ehdr as *const Elf64Ehdr as *const u8,
                buf.as_mut_ptr(),
                size_of::<Elf64Ehdr>(),
            );
            core::ptr::copy_nonoverlapping(
                &phdr as *const Elf64Phdr as *const u8,
                buf.as_mut_ptr().add(64),
                size_of::<Elf64Phdr>(),
            );
        }
        buf
    }

    #[test]
    fn valid_elf_passes() {
        let img = make_valid_image();
        assert!(validate_elf(&img).is_ok());
    }

    #[test]
    fn bad_magic_rejected() {
        let mut img = make_valid_image();
        img[0] = 0;
        assert_eq!(validate_elf(&img), Err("ERR: Invalid ELF64 magic"));
    }

    #[test]
    fn bad_ehsize_rejected() {
        let mut img = make_valid_image();
        img[52] = 10; // corrupt e_ehsize
        assert_eq!(validate_elf(&img), Err("ERR: Invalid ELF64 e_ehsize"));
    }

    #[test]
    fn bad_phentsize_rejected() {
        let mut img = make_valid_image();
        img[54] = 80; // corrupt e_phentsize != 56
        assert_eq!(
            validate_elf(&img),
            Err("ERR: Invalid ELF program header table")
        );
    }

    #[test]
    fn filesz_gt_memsz_rejected() {
        let mut img = make_valid_image();
        let phdr = Elf64Phdr {
            p_type: PT_LOAD,
            p_flags: PF_X,
            p_offset: 0,
            p_vaddr: 0x20_0000,
            p_paddr: 0x20_0000,
            p_filesz: 2048,
            p_memsz: 1024,
            p_align: 4096,
        };
        unsafe {
            core::ptr::copy_nonoverlapping(
                &phdr as *const Elf64Phdr as *const u8,
                img.as_mut_ptr().add(64),
                size_of::<Elf64Phdr>(),
            );
        }
        assert_eq!(validate_elf(&img), Err("ERR: ELF p_filesz > p_memsz"));
    }

    #[test]
    fn overlapping_segments_rejected() {
        let mut img = make_valid_image();
        img[56] = 2; // e_phnum = 2
        let phdr2 = Elf64Phdr {
            p_type: PT_LOAD,
            p_flags: PF_X,
            p_offset: 0,
            p_vaddr: 0x20_0000,
            p_paddr: 0x20_0000,
            p_filesz: 512,
            p_memsz: 4096,
            p_align: 4096,
        };
        unsafe {
            core::ptr::copy_nonoverlapping(
                &phdr2 as *const Elf64Phdr as *const u8,
                img.as_mut_ptr().add(64 + size_of::<Elf64Phdr>()),
                size_of::<Elf64Phdr>(),
            );
        }
        assert_eq!(
            validate_elf(&img),
            Err("ERR: Overlapping ELF PT_LOAD segments")
        );
    }

    #[test]
    fn exceeds_max_vaddr_rejected() {
        let mut img = make_valid_image();
        let phdr = Elf64Phdr {
            p_type: PT_LOAD,
            p_flags: PF_X,
            p_offset: 0,
            p_vaddr: 0x5000_0000, // > 1 GiB MAX_KERNEL_VADDR
            p_paddr: 0x5000_0000,
            p_filesz: 512,
            p_memsz: 4096,
            p_align: 4096,
        };
        unsafe {
            core::ptr::copy_nonoverlapping(
                &phdr as *const Elf64Phdr as *const u8,
                img.as_mut_ptr().add(64),
                size_of::<Elf64Phdr>(),
            );
        }
        assert_eq!(
            validate_elf(&img),
            Err("ERR: ELF segment exceeds supported address range")
        );
    }

    #[test]
    fn entry_outside_exec_rejected() {
        let mut img = make_valid_image();
        img[24..32].copy_from_slice(&0x30_0000u64.to_le_bytes()); // e_entry outside
        assert_eq!(
            validate_elf(&img),
            Err("ERR: ELF entry point not in executable PT_LOAD")
        );
    }

    #[test]
    fn bad_ident_version_rejected() {
        let mut img = make_valid_image();
        img[6] = 2; // corrupt EI_VERSION (must be EV_CURRENT = 1)
        assert_eq!(
            validate_elf(&img),
            Err("ERR: Unsupported ELF class, endianness, or version")
        );
    }

    #[test]
    fn entry_in_bss_rejected() {
        let mut img = make_valid_image();
        // Segment has p_vaddr=0x20_0000, p_filesz=512 (0x200), p_memsz=4096 (0x1000).
        // Point e_entry at 0x20_0200 (inside .bss tail, outside p_filesz).
        img[24..32].copy_from_slice(&0x20_0200u64.to_le_bytes());
        assert_eq!(
            validate_elf(&img),
            Err("ERR: ELF entry point not in executable PT_LOAD")
        );
    }

    #[test]
    fn malformed_program_header_table_and_permissions_rejected() {
        let mut img = make_valid_image();
        img[32..40].copy_from_slice(&32u64.to_le_bytes());
        assert_eq!(
            validate_elf(&img),
            Err("ERR: Program header table overlaps ELF header")
        );

        let mut img = make_valid_image();
        img[32..40].copy_from_slice(&65u64.to_le_bytes());
        assert_eq!(
            validate_elf(&img),
            Err("ERR: Program header table alignment invalid")
        );

        let mut img = make_valid_image();
        img[64 + 4..64 + 8].copy_from_slice(&(PF_W | PF_X).to_le_bytes());
        assert_eq!(validate_elf(&img), Err("ERR: ELF PT_LOAD violates W^X"));

        let mut img = make_valid_image();
        img[64 + 4..64 + 8].copy_from_slice(&(PF_R | 0x8).to_le_bytes());
        assert_eq!(
            validate_elf(&img),
            Err("ERR: ELF PT_LOAD has unsupported permission flags")
        );

        let mut img = make_valid_image();
        img[64 + 4..64 + 8].copy_from_slice(&PF_W.to_le_bytes());
        assert_eq!(
            validate_elf(&img),
            Err("ERR: ELF PT_LOAD has unsupported permission flags")
        );
    }

    #[test]
    fn phoff_overflow_rejected() {
        let mut img = make_valid_image();
        img[32..40].copy_from_slice(&u64::MAX.to_le_bytes());
        assert_eq!(
            validate_elf(&img),
            Err("ERR: Program header offset overflow")
        );
    }
}
