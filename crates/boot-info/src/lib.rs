#![no_std]
#![forbid(unsafe_code)]

pub const BOOT_INFO_MAGIC: u32 = 0x5A45_524F; // "ZERO"
pub const BOOT_INFO_VERSION: u32 = 3;

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Unknown = 0,
    /// Little-endian bytes `[B, G, R, X]`; matches raw `0x00RRGGBB` `u32` stores.
    Bgrx = 1,
    /// Little-endian bytes `[R, G, B, X]`; requires R/B swizzle from `0x00RRGGBB`.
    Rgbx = 2,
}

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryRegionKind {
    Usable = 1,
    Reserved = 2,
    AcpiReclaimable = 3,
    AcpiNvs = 4,
    BootloaderReclaimable = 5,
    FrameBuffer = 6,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MemoryRegion {
    pub phys_start: u64,
    pub page_count: u64,
    pub kind: MemoryRegionKind,
    pub _reserved: u32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct FramebufferInfo {
    pub addr: u64,
    pub size: u64,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub bytes_per_pixel: u32,
    pub pixel_format: PixelFormat,
    pub _pad: u32,
}

impl FramebufferInfo {
    pub const fn empty() -> Self {
        Self {
            addr: 0,
            size: 0,
            width: 0,
            height: 0,
            stride: 0,
            bytes_per_pixel: 0,
            pixel_format: PixelFormat::Unknown,
            _pad: 0,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct BootInfo {
    pub magic: u32,
    pub version: u32,
    pub rsdp_addr: u64,
    pub framebuffer: FramebufferInfo,
    pub memory_map_addr: u64,
    pub memory_map_entries: u64,
    pub kernel_stack_top: u64,
    pub kernel_stack_size: u64,
}

impl BootInfo {
    pub const fn empty() -> Self {
        Self {
            magic: BOOT_INFO_MAGIC,
            version: BOOT_INFO_VERSION,
            rsdp_addr: 0,
            framebuffer: FramebufferInfo::empty(),
            memory_map_addr: 0,
            memory_map_entries: 0,
            kernel_stack_top: 0,
            kernel_stack_size: 0,
        }
    }

    pub const fn is_valid(&self) -> bool {
        self.magic == BOOT_INFO_MAGIC
            && self.version == BOOT_INFO_VERSION
            && self.kernel_stack_top != 0
            && self.kernel_stack_size > 0
            && self.memory_map_addr != 0
            && self.memory_map_entries > 0
    }
}
