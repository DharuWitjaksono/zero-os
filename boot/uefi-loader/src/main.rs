#![no_std]
#![no_main]

use boot_info::{BootInfo, FramebufferInfo, MemoryRegion, MemoryRegionKind, PixelFormat};
use core::arch::asm;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::slice;
use elf64::{read_struct_unaligned, validate_elf, Elf64Phdr, PT_LOAD};
use uefi::boot::{self, AllocateType, MemoryType};
use uefi::mem::memory_map::MemoryMap;
use uefi::prelude::*;
use uefi::proto::console::gop::{GraphicsOutput, PixelFormat as GopPixelFormat};
use uefi::proto::media::file::{File, FileAttribute, FileInfo, FileMode};
use uefi::proto::media::fs::SimpleFileSystem;
use uefi::table::cfg::{ACPI2_GUID, ACPI_GUID};

const COM1: u16 = 0x3F8;
const KERNEL_STACK_PAGES: usize = 16; // 64 KiB dedicated stack
const MMAP_HEADROOM_ENTRIES: usize = 64;

fn serial_write_byte(b: u8) {
    unsafe {
        loop {
            let lsr: u8;
            asm!("in al, dx", out("al") lsr, in("dx") COM1 + 5, options(nomem, nostack, preserves_flags));
            if (lsr & 0x20) != 0 {
                break;
            }
        }
        asm!("out dx, al", in("dx") COM1, in("al") b, options(nomem, nostack, preserves_flags));
    }
}

fn serial_write(s: &str) {
    for b in s.bytes() {
        if b == b'\n' {
            serial_write_byte(b'\r');
        }
        serial_write_byte(b);
    }
}

fn halt_forever() -> ! {
    loop {
        unsafe {
            asm!("cli; hlt", options(nomem, nostack));
        }
    }
}

fn find_rsdp() -> u64 {
    uefi::system::with_config_table(|entries| {
        let mut acpi1 = 0u64;
        for entry in entries {
            if entry.guid == ACPI2_GUID {
                return entry.address as u64;
            }
            if entry.guid == ACPI_GUID {
                acpi1 = entry.address as u64;
            }
        }
        acpi1
    })
}

fn query_framebuffer() -> FramebufferInfo {
    let Ok(handle) = boot::get_handle_for_protocol::<GraphicsOutput>() else {
        return FramebufferInfo::empty();
    };
    let Ok(mut gop) = boot::open_protocol_exclusive::<GraphicsOutput>(handle) else {
        return FramebufferInfo::empty();
    };
    let info = gop.current_mode_info();
    let (width, height) = info.resolution();
    let stride = info.stride() as u32;
    let pixel_format = match info.pixel_format() {
        GopPixelFormat::Bgr => PixelFormat::Bgrx,
        GopPixelFormat::Rgb => PixelFormat::Rgbx,
        _ => PixelFormat::Unknown,
    };
    let mut fb = gop.frame_buffer();
    FramebufferInfo {
        addr: fb.as_mut_ptr() as u64,
        size: fb.size() as u64,
        width: width as u32,
        height: height as u32,
        stride,
        bytes_per_pixel: 4,
        pixel_format,
        _pad: 0,
    }
}

fn map_uefi_memory_type(ty: MemoryType) -> MemoryRegionKind {
    match ty {
        MemoryType::CONVENTIONAL => MemoryRegionKind::Usable,
        MemoryType::BOOT_SERVICES_CODE | MemoryType::BOOT_SERVICES_DATA => {
            MemoryRegionKind::BootloaderReclaimable
        }
        MemoryType::ACPI_RECLAIM => MemoryRegionKind::AcpiReclaimable,
        MemoryType::ACPI_NON_VOLATILE => MemoryRegionKind::AcpiNvs,
        _ => MemoryRegionKind::Reserved,
    }
}

#[entry]
fn main() -> Status {
    serial_write("ZERO_UEFI_START\n");

    let fs_handle = match boot::get_handle_for_protocol::<SimpleFileSystem>() {
        Ok(h) => h,
        Err(_) => {
            serial_write("ERR: SimpleFileSystem not found\n");
            return Status::LOAD_ERROR;
        }
    };

    let mut fs = match boot::open_protocol_exclusive::<SimpleFileSystem>(fs_handle) {
        Ok(f) => f,
        Err(_) => {
            serial_write("ERR: Failed to open SimpleFileSystem\n");
            return Status::LOAD_ERROR;
        }
    };

    let mut root = match fs.open_volume() {
        Ok(v) => v,
        Err(_) => {
            serial_write("ERR: Failed to open volume\n");
            return Status::LOAD_ERROR;
        }
    };

    let kernel_path = uefi::cstr16!("\\EFI\\ZERO\\zero-kernel.elf");
    let file_handle = match root.open(kernel_path, FileMode::Read, FileAttribute::empty()) {
        Ok(h) => h,
        Err(_) => {
            serial_write("ERR: zero-kernel.elf not found\n");
            return Status::NOT_FOUND;
        }
    };

    let mut regular_file = match file_handle.into_regular_file() {
        Some(f) => f,
        None => {
            serial_write("ERR: zero-kernel.elf is not a regular file\n");
            return Status::LOAD_ERROR;
        }
    };

    let mut info_buf = [0u8; 256];
    let file_info = match regular_file.get_info::<FileInfo>(&mut info_buf) {
        Ok(info) => info,
        Err(_) => {
            serial_write("ERR: Failed to read FileInfo\n");
            return Status::LOAD_ERROR;
        }
    };

    let file_size = file_info.file_size() as usize;
    if file_size == 0 {
        serial_write("ERR: Empty kernel ELF\n");
        return Status::LOAD_ERROR;
    }

    let pages = file_size.div_ceil(4096);
    let buf_non_null =
        match boot::allocate_pages(AllocateType::AnyPages, MemoryType::LOADER_DATA, pages) {
            Ok(ptr) => ptr,
            Err(_) => return Status::OUT_OF_RESOURCES,
        };
    let buf_ptr = buf_non_null.as_ptr();

    let elf_bytes = unsafe { slice::from_raw_parts_mut(buf_ptr, file_size) };
    let mut total_read = 0usize;
    while total_read < file_size {
        match regular_file.read(&mut elf_bytes[total_read..]) {
            Ok(0) => {
                serial_write("ERR: Unexpected EOF while reading kernel ELF\n");
                let _ = unsafe { boot::free_pages(buf_non_null, pages) };
                return Status::LOAD_ERROR;
            }
            Ok(n) => total_read += n,
            Err(_) => {
                serial_write("ERR: Failed to read kernel ELF\n");
                let _ = unsafe { boot::free_pages(buf_non_null, pages) };
                return Status::LOAD_ERROR;
            }
        }
    }

    drop(regular_file);
    drop(root);
    drop(fs);

    let ehdr = match validate_elf(elf_bytes) {
        Ok(hdr) => hdr,
        Err(msg) => {
            serial_write(msg);
            serial_write("\n");
            let _ = unsafe { boot::free_pages(buf_non_null, pages) };
            return Status::LOAD_ERROR;
        }
    };

    for i in 0..(ehdr.e_phnum as usize) {
        let off = (ehdr.e_phoff as usize) + i * (ehdr.e_phentsize as usize);
        // SAFETY: `Elf64Phdr` is `#[repr(C)]` with only plain integer fields (every bit pattern
        // is valid), and `validate_elf` already verified program header bounds.
        let phdr: Elf64Phdr = unsafe { read_struct_unaligned(elf_bytes, off) }.unwrap();
        if phdr.p_type != PT_LOAD {
            continue;
        }

        let seg_pages = (phdr.p_memsz as usize).div_ceil(4096);
        let dst = match boot::allocate_pages(
            AllocateType::Address(phdr.p_vaddr),
            MemoryType::LOADER_DATA,
            seg_pages,
        ) {
            Ok(ptr) => ptr.as_ptr(),
            Err(_) => {
                serial_write("ERR: Failed to allocate segment pages\n");
                let _ = unsafe { boot::free_pages(buf_non_null, pages) };
                return Status::OUT_OF_RESOURCES;
            }
        };

        unsafe {
            core::ptr::write_bytes(dst, 0, phdr.p_memsz as usize);
            core::ptr::copy_nonoverlapping(
                elf_bytes.as_ptr().add(phdr.p_offset as usize),
                dst,
                phdr.p_filesz as usize,
            );
        }
    }

    // Release the temporary LOADER_DATA ELF staging buffer before exit_boot_services() so it
    // returns to CONVENTIONAL (Usable) memory rather than leaking as Reserved.
    let _ = unsafe { boot::free_pages(buf_non_null, pages) };

    let stack_base = match boot::allocate_pages(
        AllocateType::AnyPages,
        MemoryType::LOADER_DATA,
        KERNEL_STACK_PAGES,
    ) {
        Ok(ptr) => ptr.as_ptr() as u64,
        Err(_) => return Status::OUT_OF_RESOURCES,
    };
    let kernel_stack_size = (KERNEL_STACK_PAGES * 4096) as u64;
    let kernel_stack_top = (stack_base + kernel_stack_size) & !0xFu64;

    let boot_info_ptr =
        match boot::allocate_pages(AllocateType::AnyPages, MemoryType::LOADER_DATA, 1) {
            Ok(ptr) => ptr.as_ptr() as *mut BootInfo,
            Err(_) => return Status::OUT_OF_RESOURCES,
        };

    let current_mmap = match boot::memory_map(MemoryType::LOADER_DATA) {
        Ok(m) => m,
        Err(_) => {
            serial_write("ERR: Failed to query UEFI memory map\n");
            return Status::LOAD_ERROR;
        }
    };
    let mmap_capacity = current_mmap.entries().len() + MMAP_HEADROOM_ENTRIES;
    drop(current_mmap);

    let mmap_bytes = mmap_capacity * size_of::<MemoryRegion>();
    let mmap_pages = mmap_bytes.div_ceil(4096);
    let mmap_buf_ptr =
        match boot::allocate_pages(AllocateType::AnyPages, MemoryType::LOADER_DATA, mmap_pages) {
            Ok(ptr) => ptr.as_ptr() as *mut MemoryRegion,
            Err(_) => return Status::OUT_OF_RESOURCES,
        };

    let rsdp_addr = find_rsdp();
    let framebuffer = query_framebuffer();

    let mmap = unsafe { boot::exit_boot_services(MemoryType::LOADER_DATA) };

    if mmap.entries().len() > mmap_capacity {
        serial_write("ERR: Memory map exceeded allocated capacity\n");
        halt_forever();
    }

    let mut region_count = 0usize;
    for desc in mmap.entries() {
        unsafe {
            *mmap_buf_ptr.add(region_count) = MemoryRegion {
                phys_start: desc.phys_start,
                page_count: desc.page_count,
                kind: map_uefi_memory_type(desc.ty),
                _reserved: 0,
            };
        }
        region_count += 1;
    }

    unsafe {
        *boot_info_ptr = BootInfo {
            magic: boot_info::BOOT_INFO_MAGIC,
            version: boot_info::BOOT_INFO_VERSION,
            rsdp_addr,
            framebuffer,
            memory_map_addr: mmap_buf_ptr as u64,
            memory_map_entries: region_count as u64,
            kernel_stack_top,
            kernel_stack_size,
        };

        asm!(
            "cli",
            "cld",
            "mov rsp, {stack}",
            "xor rbp, rbp",
            "call {entry}",
            stack = in(reg) kernel_stack_top,
            entry = in(reg) ehdr.e_entry,
            in("rdi") boot_info_ptr as u64,
            options(noreturn)
        );
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    serial_write("ERR: UEFI_LOADER_PANIC\n");
    halt_forever();
}
