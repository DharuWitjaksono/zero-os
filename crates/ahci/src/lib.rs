#![no_std]

use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{fence, Ordering};

const HBA_GHC_PI: u64 = 0x0C;
const HBA_PORT_BASE: u64 = 0x100;
const HBA_PORT_STRIDE: u64 = 0x80;

const PORT_CLB: u64 = 0x00;
const PORT_CLBU: u64 = 0x04;
const PORT_FB: u64 = 0x08;
const PORT_FBU: u64 = 0x0C;
const PORT_IS: u64 = 0x10;
const PORT_CMD: u64 = 0x18;
const PORT_TFD: u64 = 0x20;
const PORT_SIG: u64 = 0x24;
const PORT_SSTS: u64 = 0x28;
const PORT_SERR: u64 = 0x30;
const PORT_CI: u64 = 0x38;

const PORT_CMD_ST: u32 = 1 << 0;
const PORT_CMD_FRE: u32 = 1 << 4;
const PORT_CMD_FR: u32 = 1 << 14;
const PORT_CMD_CR: u32 = 1 << 15;

const PORT_IS_TFES: u32 = 1 << 30;
const PORT_TFD_ERR: u32 = 1 << 0;
const PORT_TFD_DRQ: u32 = 1 << 3;
const PORT_TFD_BSY: u32 = 1 << 7;

const SATA_SIG_ATA: u32 = 0x0000_0101;
const ATA_CMD_READ_DMA_EXT: u8 = 0x25;
const FIS_TYPE_REG_H2D: u8 = 0x27;
const POLL_LIMIT: u32 = 5_000_000;

const MAX_LBA48: u64 = 0x0000_FFFF_FFFF_FFFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AhciError {
    NullAbar,
    InvalidPort,
    InvalidLba,
    NoActivePort,
    Timeout,
    TaskFileError(u8),
    InvalidSignature,
    InvalidBpb,
    UnsupportedSectorSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FatBpbInfo {
    pub bytes_per_sector: u16,
    pub sectors_per_cluster: u8,
    pub reserved_sectors: u16,
    pub num_fats: u8,
    pub root_entry_count: u16,
    pub root_cluster: u32,
    pub total_sectors: u32,
    pub fat_size: u32,
}

impl FatBpbInfo {
    /// Compute the LBA of the first root directory sector for either FAT16 or FAT32.
    pub const fn root_dir_lba(&self, part_lba: u64) -> u64 {
        let fat_area = (self.num_fats as u64) * (self.fat_size as u64);
        let first_after_fats = part_lba + (self.reserved_sectors as u64) + fat_area;
        if self.root_entry_count > 0 {
            first_after_fats
        } else {
            let clus = self.root_cluster.saturating_sub(2);
            first_after_fats + (clus as u64) * (self.sectors_per_cluster as u64)
        }
    }

    pub const fn is_fat32(&self) -> bool {
        self.root_entry_count == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FatDirEntry {
    pub attr: u8,
    pub first_cluster: u32,
    pub file_size: u32,
}

/// 4 KiB-aligned DMA workspace for single-sector read-only AHCI transfers.
/// Placed in static kernel memory (identity-mapped phys == virt).
#[repr(C, align(4096))]
pub struct AhciDmaWorkspace {
    /// 32 command headers * 32 bytes = 1024 bytes (1 KiB aligned).
    pub cmd_list: [u8; 1024],
    /// Received FIS structure (256 bytes, 256-byte aligned).
    pub rx_fis: [u8; 256],
    /// Single command table (256 bytes, 128-byte aligned).
    pub cmd_table: [u8; 256],
    /// Padding up to offset 2048 for clean separation.
    pub _pad: [u8; 512],
    /// 512-byte DMA sector receive buffer.
    pub data_buf: [u8; 512],
}

impl Default for AhciDmaWorkspace {
    fn default() -> Self {
        Self::new()
    }
}

impl AhciDmaWorkspace {
    pub const fn new() -> Self {
        Self {
            cmd_list: [0u8; 1024],
            rx_fis: [0u8; 256],
            cmd_table: [0u8; 256],
            _pad: [0u8; 512],
            data_buf: [0u8; 512],
        }
    }
}

#[inline]
const fn port_addr(abar: u64, port: u8, reg: u64) -> u64 {
    abar.wrapping_add(HBA_PORT_BASE)
        .wrapping_add((port as u64) * HBA_PORT_STRIDE)
        .wrapping_add(reg)
}

#[inline]
unsafe fn mmio_read32(addr: u64) -> u32 {
    // SAFETY: Caller guarantees `addr` is inside the mapped AHCI ABAR MMIO window.
    read_volatile(addr as *const u32)
}

#[inline]
unsafe fn mmio_write32(addr: u64, val: u32) {
    // SAFETY: Caller guarantees `addr` is inside the mapped AHCI ABAR MMIO window.
    write_volatile(addr as *mut u32, val);
}

#[inline]
fn write_le32(buf: &mut [u8], off: usize, val: u32) {
    buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
}

#[inline]
fn read_le16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([buf[off], buf[off + 1]])
}

#[inline]
fn read_le32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

/// Find the first active SATA ATA port (`DET == 3`, `IPM == 1`, `SIG == 0x0000_0101`).
///
/// # Safety
/// `abar` must be a valid mapped AHCI BAR5 MMIO base address.
pub unsafe fn find_sata_port(abar: u64) -> Result<u8, AhciError> {
    if abar == 0 {
        return Err(AhciError::NullAbar);
    }
    let pi = mmio_read32(abar.wrapping_add(HBA_GHC_PI));
    for port in 0u8..32 {
        if (pi & (1u32 << port)) == 0 {
            continue;
        }
        let ssts = mmio_read32(port_addr(abar, port, PORT_SSTS));
        let det = ssts & 0x0F;
        let ipm = (ssts >> 8) & 0x0F;
        if det != 3 || ipm != 1 {
            continue;
        }
        let sig = mmio_read32(port_addr(abar, port, PORT_SIG));
        if sig == SATA_SIG_ATA {
            return Ok(port);
        }
    }
    Err(AhciError::NoActivePort)
}

unsafe fn stop_port_cmd(abar: u64, port: u8) -> Result<(), AhciError> {
    let mut cmd = mmio_read32(port_addr(abar, port, PORT_CMD));
    cmd &= !PORT_CMD_ST;
    mmio_write32(port_addr(abar, port, PORT_CMD), cmd);
    let mut cr_cleared = false;
    for _ in 0..POLL_LIMIT {
        if (mmio_read32(port_addr(abar, port, PORT_CMD)) & PORT_CMD_CR) == 0 {
            cr_cleared = true;
            break;
        }
        core::hint::spin_loop();
    }
    if !cr_cleared {
        return Err(AhciError::Timeout);
    }
    let mut cmd = mmio_read32(port_addr(abar, port, PORT_CMD));
    cmd &= !PORT_CMD_FRE;
    mmio_write32(port_addr(abar, port, PORT_CMD), cmd);
    for _ in 0..POLL_LIMIT {
        let cur = mmio_read32(port_addr(abar, port, PORT_CMD));
        if (cur & (PORT_CMD_FR | PORT_CMD_CR)) == 0 {
            return Ok(());
        }
        core::hint::spin_loop();
    }
    Err(AhciError::Timeout)
}

/// Read a single 512-byte sector using strictly read-only `ATA_CMD_READ_DMA_EXT` (`0x25`).
///
/// # Verification Contract
/// - `requires`: `abar != 0`, `port < 32`, `ws` resides in identity-mapped DMA-accessible RAM.
/// - `ensures`: on `Ok(())`, `out` contains the 512 bytes read from `lba` on `port`.
/// - `error`: returns `NullAbar`, `InvalidPort`, `InvalidLba`, `TaskFileError`, or `Timeout`.
///
/// # Safety
/// `abar` must point to a mapped AHCI controller BAR5 MMIO region and `ws` must be physically
/// contiguous at its virtual address (identity map).
pub unsafe fn read_sector_ro(
    abar: u64,
    port: u8,
    lba: u64,
    out: &mut [u8; 512],
    ws: &mut AhciDmaWorkspace,
) -> Result<(), AhciError> {
    if abar == 0 {
        return Err(AhciError::NullAbar);
    }
    if port >= 32 {
        return Err(AhciError::InvalidPort);
    }
    if lba > MAX_LBA48 {
        return Err(AhciError::InvalidLba);
    }

    stop_port_cmd(abar, port)?;

    ws.cmd_list.fill(0);
    ws.rx_fis.fill(0);
    ws.cmd_table.fill(0);
    ws.data_buf.fill(0);

    let clb = ws.cmd_list.as_ptr() as u64;
    let fb = ws.rx_fis.as_ptr() as u64;
    let ctb = ws.cmd_table.as_ptr() as u64;
    let db = ws.data_buf.as_ptr() as u64;

    mmio_write32(port_addr(abar, port, PORT_CLB), clb as u32);
    mmio_write32(port_addr(abar, port, PORT_CLBU), (clb >> 32) as u32);
    mmio_write32(port_addr(abar, port, PORT_FB), fb as u32);
    mmio_write32(port_addr(abar, port, PORT_FBU), (fb >> 32) as u32);

    // Clear stale interrupt/error status.
    mmio_write32(port_addr(abar, port, PORT_SERR), 0xFFFF_FFFF);
    mmio_write32(port_addr(abar, port, PORT_IS), 0xFFFF_FFFF);

    // Command Header 0: CFL = 5 DWORDs (20-byte H2D FIS), W = 0 (read-only), PRDTL = 1.
    let flags: u32 = 5 | (1 << 16);
    write_le32(&mut ws.cmd_list, 0, flags);
    write_le32(&mut ws.cmd_list, 4, 0);
    write_le32(&mut ws.cmd_list, 8, ctb as u32);
    write_le32(&mut ws.cmd_list, 12, (ctb >> 32) as u32);

    // PRDT entry 0 at offset 0x80 in command table: 512 bytes (DBC = 511).
    write_le32(&mut ws.cmd_table, 0x80, db as u32);
    write_le32(&mut ws.cmd_table, 0x84, (db >> 32) as u32);
    write_le32(&mut ws.cmd_table, 0x88, 0);
    write_le32(&mut ws.cmd_table, 0x8C, 511 | (1 << 31));

    // H2D Register FIS at offset 0x00 in command table.
    ws.cmd_table[0] = FIS_TYPE_REG_H2D;
    ws.cmd_table[1] = 0x80; // C bit = 1 (command)
    ws.cmd_table[2] = ATA_CMD_READ_DMA_EXT;
    ws.cmd_table[3] = 0; // features
    ws.cmd_table[4] = (lba & 0xFF) as u8;
    ws.cmd_table[5] = ((lba >> 8) & 0xFF) as u8;
    ws.cmd_table[6] = ((lba >> 16) & 0xFF) as u8;
    ws.cmd_table[7] = 0x40; // LBA mode
    ws.cmd_table[8] = ((lba >> 24) & 0xFF) as u8;
    ws.cmd_table[9] = ((lba >> 32) & 0xFF) as u8;
    ws.cmd_table[10] = ((lba >> 40) & 0xFF) as u8;
    ws.cmd_table[11] = 0; // features exp
    ws.cmd_table[12] = 1; // sector count low = 1
    ws.cmd_table[13] = 0; // sector count high = 0

    // Wait for device ready.
    let mut ready = false;
    for _ in 0..POLL_LIMIT {
        let tfd = mmio_read32(port_addr(abar, port, PORT_TFD));
        if (tfd & (PORT_TFD_BSY | PORT_TFD_DRQ)) == 0 {
            ready = true;
            break;
        }
        core::hint::spin_loop();
    }
    if !ready {
        return Err(AhciError::Timeout);
    }

    let cmd = mmio_read32(port_addr(abar, port, PORT_CMD)) | PORT_CMD_FRE;
    mmio_write32(port_addr(abar, port, PORT_CMD), cmd);
    let cmd = mmio_read32(port_addr(abar, port, PORT_CMD)) | PORT_CMD_ST;
    mmio_write32(port_addr(abar, port, PORT_CMD), cmd);

    fence(Ordering::SeqCst);
    mmio_write32(port_addr(abar, port, PORT_CI), 1);

    let mut completed = false;
    for _ in 0..POLL_LIMIT {
        let is = mmio_read32(port_addr(abar, port, PORT_IS));
        if (is & PORT_IS_TFES) != 0 {
            let err = ((mmio_read32(port_addr(abar, port, PORT_TFD)) >> 8) & 0xFF) as u8;
            let _ = stop_port_cmd(abar, port);
            return Err(AhciError::TaskFileError(err));
        }
        let ci = mmio_read32(port_addr(abar, port, PORT_CI));
        if (ci & 1) == 0 {
            completed = true;
            break;
        }
        core::hint::spin_loop();
    }

    fence(Ordering::SeqCst);
    stop_port_cmd(abar, port)?;

    if !completed {
        return Err(AhciError::Timeout);
    }
    let tfd = mmio_read32(port_addr(abar, port, PORT_TFD));
    if (tfd & PORT_TFD_ERR) != 0 {
        return Err(AhciError::TaskFileError(((tfd >> 8) & 0xFF) as u8));
    }

    out.copy_from_slice(&ws.data_buf);
    Ok(())
}

/// A validated primary partition extent from an MBR partition table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MbrPartition {
    pub lba_start: u32,
    pub sector_count: u32,
}

/// Select a FAT-compatible primary MBR partition after validating all four entries.
/// Prefer an EFI System Partition, then an active FAT partition, then the first FAT partition.
pub fn parse_mbr_first_partition_extent(sector: &[u8; 512]) -> Option<MbrPartition> {
    if sector[510] != 0x55 || sector[511] != 0xAA {
        return None;
    }

    let mut active_partition = None;
    let mut efi_partition = None;
    let mut first_valid_partition = None;
    let mut active_seen = false;
    let mut extents = [(0u64, 0u64); 4];
    let mut extent_count = 0usize;

    for idx in 0..4 {
        let off = 446 + idx * 16;
        let entry = &sector[off..off + 16];
        let boot_ind = entry[0];
        if boot_ind != 0x00 && boot_ind != 0x80 {
            return None;
        }

        let part_type = entry[4];
        // A zero partition type marks an unused slot. Its CHS/LBA payload is not
        // authoritative; require only that an unused entry is not marked active.
        if part_type == 0 {
            if boot_ind != 0x00 {
                return None;
            }
            continue;
        }

        // This probe expects a FAT16/FAT32 VBR; skip protective GPT, Linux, and extended containers.
        let fat_compatible = matches!(
            part_type,
            0x04 | 0x06 | 0x0B | 0x0C | 0x0E | 0x16 | 0x1B | 0x1C | 0xEF
        );

        let lba_start = read_le32(sector, off + 8);
        let sector_count = read_le32(sector, off + 12);

        // Reject zero-length partitions and extents beyond the 32-bit MBR LBA address space.
        if lba_start == 0 || sector_count == 0 {
            return None;
        }
        let start_lba = lba_start as u64;
        let end_lba = start_lba + sector_count as u64;
        if end_lba > (u32::MAX as u64) + 1 || end_lba <= start_lba {
            return None;
        }

        // Primary MBR extents must not overlap one another.
        if extents[..extent_count]
            .iter()
            .any(|(start, end)| start_lba < *end && end_lba > *start)
        {
            return None;
        }
        extents[extent_count] = (start_lba, end_lba);
        extent_count += 1;

        if boot_ind == 0x80 {
            // The MBR format permits at most one active partition, regardless of type.
            if active_seen {
                return None;
            }
            active_seen = true;
        }

        if fat_compatible {
            let partition = MbrPartition {
                lba_start,
                sector_count,
            };
            if first_valid_partition.is_none() {
                first_valid_partition = Some(partition);
            }
            if boot_ind == 0x80 {
                active_partition = Some(partition);
            }
            if part_type == 0xEF && efi_partition.is_none() {
                efi_partition = Some(partition);
            }
        }
    }

    // Prefer an explicitly typed ESP, then active FAT, then inactive FAT.
    efi_partition.or(active_partition).or(first_valid_partition)
}

/// Backwards-compatible helper returning the selected FAT-compatible partition's start LBA.
pub fn parse_mbr_first_partition(sector: &[u8; 512]) -> Option<u32> {
    parse_mbr_first_partition_extent(sector).map(|partition| partition.lba_start)
}

/// Parse a FAT16/FAT32 BIOS Parameter Block (BPB) from a 512-byte boot sector.
///
/// # Verification Contract
/// - `requires`: `sector` is a 512-byte boot sector read from LBA 0 or a FAT partition VBR.
/// - `ensures`: returns validated geometry (`bytes_per_sector`, `sectors_per_cluster`, `fat_size`),
///   rejects FAT12 (`< 4085` data clusters), validates FAT16/FAT32 cluster thresholds, and verifies
///   FAT32 `root_cluster` lies in `[2, cluster_count + 2)`.
/// - `error`: returns `InvalidSignature` if trailing bytes are not `0x55AA`, `UnsupportedSectorSize`,
///   or `InvalidBpb`.
pub fn parse_fat_bpb(sector: &[u8; 512]) -> Result<FatBpbInfo, AhciError> {
    if sector[510] != 0x55 || sector[511] != 0xAA {
        return Err(AhciError::InvalidSignature);
    }
    let bytes_per_sector = read_le16(sector, 11);
    if bytes_per_sector == 0 {
        return Err(AhciError::InvalidBpb);
    }
    if bytes_per_sector != 512 {
        return Err(AhciError::UnsupportedSectorSize);
    }
    let sectors_per_cluster = sector[13];
    if sectors_per_cluster == 0
        || !sectors_per_cluster.is_power_of_two()
        || sectors_per_cluster > 128
    {
        return Err(AhciError::InvalidBpb);
    }
    let reserved_sectors = read_le16(sector, 14);
    let num_fats = sector[16];
    let root_entry_count = read_le16(sector, 17);
    if reserved_sectors == 0 || !(1..=2).contains(&num_fats) {
        return Err(AhciError::InvalidBpb);
    }
    let total_16 = read_le16(sector, 19) as u32;
    let total_32 = read_le32(sector, 32);
    // BPB_TotSec16 and BPB_TotSec32 are mutually exclusive representations.
    if total_16 != 0 && total_32 != 0 {
        return Err(AhciError::InvalidBpb);
    }
    let total_sectors = if total_16 != 0 { total_16 } else { total_32 };
    let media = sector[21];
    if !matches!(media, 0xF0 | 0xF8..=0xFF) {
        return Err(AhciError::InvalidBpb);
    }
    let fat_16 = read_le16(sector, 22) as u32;
    let fat_32 = read_le32(sector, 36);
    let is_fat32 = root_entry_count == 0;
    if is_fat32 && total_16 != 0 {
        return Err(AhciError::InvalidBpb);
    }
    // BPB_RootEntCnt and BPB_FATSz16 distinguish FAT32 from FAT12/16.
    // Reject hybrid layouts rather than silently selecting a fallback field.
    if (is_fat32 && fat_16 != 0) || (!is_fat32 && (fat_16 == 0 || root_entry_count % 16 != 0)) {
        return Err(AhciError::InvalidBpb);
    }
    let fat_size = if is_fat32 { fat_32 } else { fat_16 };
    if total_sectors == 0 || fat_size == 0 {
        return Err(AhciError::InvalidBpb);
    }

    let fat_area = (num_fats as u64)
        .checked_mul(fat_size as u64)
        .ok_or(AhciError::InvalidBpb)?;
    let root_dir_sectors = ((root_entry_count as u64) * 32).div_ceil(512);
    let first_data_sector = (reserved_sectors as u64)
        .checked_add(fat_area)
        .and_then(|v| v.checked_add(root_dir_sectors))
        .ok_or(AhciError::InvalidBpb)?;
    if first_data_sector >= total_sectors as u64 {
        return Err(AhciError::InvalidBpb);
    }
    let data_sectors = (total_sectors as u64) - first_data_sector;
    let cluster_count = data_sectors / (sectors_per_cluster as u64);

    // Microsoft FAT spec cluster-count thresholds: FAT12 < 4085, FAT16 4085..65525, FAT32 >= 65525.
    if cluster_count < 4085 {
        return Err(AhciError::InvalidBpb);
    }
    if is_fat32 {
        if cluster_count < 65_525 {
            return Err(AhciError::InvalidBpb);
        }
    } else if cluster_count >= 65_525 {
        return Err(AhciError::InvalidBpb);
    }

    // The FAT must contain an entry for every data cluster plus the two reserved entries.
    let fat_bytes = (fat_size as u64)
        .checked_mul(512)
        .ok_or(AhciError::InvalidBpb)?;
    let fat_entry_bytes = if is_fat32 { 4 } else { 2 };
    if fat_bytes / fat_entry_bytes < cluster_count.saturating_add(2) {
        return Err(AhciError::InvalidBpb);
    }

    if is_fat32 {
        let ext_flags = read_le16(sector, 40);
        // BPB_ExtFlags bits 4..6 and 8..15 are reserved. If mirroring is disabled,
        // the selected active FAT index must be within BPB_NumFATs.
        if (ext_flags & 0xFF70) != 0
            || ((ext_flags & 0x0080) == 0 && (ext_flags & 0x000F) != 0)
            || ((ext_flags & 0x0080) != 0 && (ext_flags & 0x000F) >= num_fats as u16)
            || read_le16(sector, 42) != 0
            || sector[52..64].iter().any(|byte| *byte != 0)
        {
            return Err(AhciError::InvalidBpb);
        }

        let fs_info = read_le16(sector, 48);
        let backup_boot = read_le16(sector, 50);
        if (fs_info != 0xFFFF && (fs_info == 0 || fs_info >= reserved_sectors))
            || (backup_boot != 0 && backup_boot != 6)
            || (backup_boot != 0 && backup_boot >= reserved_sectors)
        {
            return Err(AhciError::InvalidBpb);
        }

        // FAT32 valid data cluster numbers span 2..=0x0FFF_FFF5 (0x0FFF_FFF4 clusters total);
        // 0x0FFF_FFF6 (reserved), 0x0FFF_FFF7 (bad), and 0x0FFF_FFF8..=0x0FFF_FFFF (EOC) are excluded.
        const FAT32_MAX_CLUSTER_COUNT: u64 = 0x0FFF_FFF4;
        if cluster_count > FAT32_MAX_CLUSTER_COUNT {
            return Err(AhciError::InvalidBpb);
        }
    }

    let root_cluster = if is_fat32 {
        const FAT32_MIN_DATA_CLUSTER: u32 = 2;
        const FAT32_MAX_VALID_CLUSTER: u32 = 0x0FFF_FFF5;
        let rc = read_le32(sector, 44);
        if (rc & 0xF000_0000) != 0
            || !(FAT32_MIN_DATA_CLUSTER..=FAT32_MAX_VALID_CLUSTER).contains(&rc)
            || (rc as u64) >= cluster_count.saturating_add(2)
        {
            return Err(AhciError::InvalidBpb);
        }
        rc
    } else {
        0
    };

    Ok(FatBpbInfo {
        bytes_per_sector,
        sectors_per_cluster,
        reserved_sectors,
        num_fats,
        root_entry_count,
        root_cluster,
        total_sectors,
        fat_size,
    })
}

/// Find a short 8.3 directory entry (11 uppercase ASCII bytes, space-padded) in a 512-byte
/// FAT directory sector, skipping deleted (`0xE5`) and LFN (`attr == 0x0F`) entries.
pub fn find_dir_entry_83(sector: &[u8; 512], name_11: &[u8; 11]) -> Option<FatDirEntry> {
    for i in 0..16 {
        let off = i * 32;
        let first = sector[off];
        if first == 0x00 {
            return None;
        }
        if first == 0xE5 {
            continue;
        }
        let attr = sector[off + 11];
        if attr == 0x0F {
            continue;
        }
        if &sector[off..off + 11] == name_11 {
            let hi = read_le16(sector, off + 20) as u32;
            let lo = read_le16(sector, off + 26) as u32;
            let file_size = read_le32(sector, off + 28);
            return Some(FatDirEntry {
                attr,
                first_cluster: (hi << 16) | lo,
                file_size,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_mbr_valid_and_rejects_bad_sig() {
        let mut sector = [0u8; 512];
        sector[446] = 0x80; // active
        sector[446 + 4] = 0x0C; // FAT32 LBA
        sector[446 + 8..446 + 12].copy_from_slice(&2048u32.to_le_bytes());
        sector[446 + 12..446 + 16].copy_from_slice(&4096u32.to_le_bytes());
        assert_eq!(parse_mbr_first_partition(&sector), None);
        sector[510] = 0x55;
        sector[511] = 0xAA;
        assert_eq!(parse_mbr_first_partition(&sector), Some(2048));
        assert_eq!(
            parse_mbr_first_partition_extent(&sector),
            Some(MbrPartition {
                lba_start: 2048,
                sector_count: 4096,
            })
        );

        // Entry 1 inactive, entry 2 active -> selects entry 2 after validating all entries.
        sector[446] = 0x00;
        sector[446 + 12..446 + 16].copy_from_slice(&2048u32.to_le_bytes());
        let e2 = 446 + 16;
        sector[e2] = 0x80;
        sector[e2 + 4] = 0x0C;
        sector[e2 + 8..e2 + 12].copy_from_slice(&4096u32.to_le_bytes());
        sector[e2 + 12..e2 + 16].copy_from_slice(&4096u32.to_le_bytes());
        assert_eq!(parse_mbr_first_partition(&sector), Some(4096));

        // If no entry is marked active, fall back to the first FAT-compatible partition.
        sector[e2] = 0x00;
        assert_eq!(parse_mbr_first_partition(&sector), Some(2048));
        sector[e2] = 0x80;

        // A non-FAT active partition must not hide a later inactive FAT volume.
        sector[446] = 0x80; // active Linux partition
        sector[446 + 4] = 0x83; // Linux
        sector[e2] = 0x00;
        assert_eq!(parse_mbr_first_partition(&sector), Some(4096));
        sector[446] = 0x00;
        sector[446 + 4] = 0x0C;
        sector[e2] = 0x00;

        // An EFI System Partition takes priority over a generic active FAT partition.
        sector[446] = 0x80;
        sector[446 + 4] = 0x06; // FAT16
        sector[e2 + 4] = 0xEF; // EFI System Partition
        assert_eq!(parse_mbr_first_partition(&sector), Some(4096));
        sector[446] = 0x00;
        sector[446 + 4] = 0x0C;
        sector[e2] = 0x80;
        sector[e2 + 4] = 0x0C;

        // A protective GPT MBR is not a FAT partition candidate.
        let mut protective = [0u8; 512];
        protective[510] = 0x55;
        protective[511] = 0xAA;
        protective[446 + 4] = 0xEE;
        protective[446 + 8..446 + 12].copy_from_slice(&1u32.to_le_bytes());
        protective[446 + 12..446 + 16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(parse_mbr_first_partition(&protective), None);

        // Invalid boot indicator in a later entry must reject even after an active entry.
        sector[446 + 32] = 0x01;
        assert_eq!(parse_mbr_first_partition(&sector), None);
        sector[446 + 32] = 0x00;

        // Multiple active partitions are invalid.
        sector[446] = 0x80;
        assert_eq!(parse_mbr_first_partition(&sector), None);

        // Unused type-zero entries may contain stale CHS/LBA bytes; ignore their payload.
        sector[446] = 0x00;
        sector[446 + 32 + 1] = 1;
        assert_eq!(parse_mbr_first_partition(&sector), Some(4096));
        sector[446 + 32 + 1] = 0;

        // LBA end overflow and overlapping primary extents must be rejected.
        sector[446 + 16] = 0x00;
        sector[446] = 0x80;
        sector[446 + 4] = 0x0C;
        sector[446 + 8..446 + 12].copy_from_slice(&u32::MAX.to_le_bytes());
        sector[446 + 12..446 + 16].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(parse_mbr_first_partition(&sector), None);

        // The exclusive end may equal 2^32: the final 32-bit LBA is still addressable.
        sector[446 + 12..446 + 16].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(parse_mbr_first_partition(&sector), Some(u32::MAX));

        sector[446 + 8..446 + 12].copy_from_slice(&2048u32.to_le_bytes());
        sector[446 + 12..446 + 16].copy_from_slice(&4096u32.to_le_bytes());
        let e2 = 446 + 16;
        sector[e2] = 0x00;
        sector[e2 + 4] = 0x83;
        sector[e2 + 8..e2 + 12].copy_from_slice(&4096u32.to_le_bytes());
        sector[e2 + 12..e2 + 16].copy_from_slice(&4096u32.to_le_bytes());
        assert_eq!(parse_mbr_first_partition(&sector), None);
    }

    #[test]
    fn parse_fat_bpb_valid_and_rejects_invalid() {
        let mut sector = [0u8; 512];
        sector[11..13].copy_from_slice(&512u16.to_le_bytes());
        sector[21] = 0xF8; // fixed-media descriptor
        sector[13] = 8;
        sector[14..16].copy_from_slice(&32u16.to_le_bytes());
        sector[16] = 2;
        sector[32..36].copy_from_slice(&530_000u32.to_le_bytes()); // >= 65525 clusters
        sector[36..40].copy_from_slice(&1024u32.to_le_bytes());
        sector[44..48].copy_from_slice(&2u32.to_le_bytes()); // root_cluster = 2
        sector[48..50].copy_from_slice(&1u16.to_le_bytes()); // FSInfo sector
        sector[50..52].copy_from_slice(&6u16.to_le_bytes()); // backup boot sector
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidSignature));

        sector[510] = 0x55;
        sector[511] = 0xAA;
        let info = parse_fat_bpb(&sector).expect("valid FAT32 BPB");
        assert_eq!(info.bytes_per_sector, 512);

        // The 16-bit and 32-bit total-sector fields must not both be populated.
        sector[19..21].copy_from_slice(&65_535u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[19..21].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(info.sectors_per_cluster, 8);
        assert_eq!(info.reserved_sectors, 32);
        assert_eq!(info.num_fats, 2);
        assert_eq!(info.total_sectors, 530_000);
        assert_eq!(info.fat_size, 1024);
        assert_eq!(info.root_cluster, 2);

        // FAT32 must use TotSec32; TotSec16 is reserved for this variant.
        sector[19..21].copy_from_slice(&1u16.to_le_bytes());
        sector[32..36].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[19..21].copy_from_slice(&0u16.to_le_bytes());
        sector[32..36].copy_from_slice(&530_000u32.to_le_bytes());

        // Media descriptor must be one of the FAT-defined values.
        sector[21] = 0xF7;
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[21] = 0xF8;

        // FAT32 root_cluster < 2 rejected.
        sector[44..48].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        // root_cluster must also remain below cluster_count + 2 (65,992 here).
        sector[44..48].copy_from_slice(&65_992u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[44..48].copy_from_slice(&2u32.to_le_bytes());

        // FAT32 must not advertise the FAT16 size field.
        sector[22..24].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[22..24].copy_from_slice(&0u16.to_le_bytes());

        // FAT32 reserved ExtFlags bits and unsupported FS version are rejected.
        sector[40..42].copy_from_slice(&0x0010u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[40..42].copy_from_slice(&0u16.to_le_bytes());
        sector[42..44].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[42..44].copy_from_slice(&0u16.to_le_bytes());

        // Disabled mirroring may select only an existing FAT.
        sector[40..42].copy_from_slice(&0x0082u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        // With mirroring enabled, the active-FAT index nibble is reserved and must be zero.
        sector[40..42].copy_from_slice(&0x0001u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[40..42].copy_from_slice(&0u16.to_le_bytes());

        // FAT32 root cluster is a 28-bit cluster number, never a value with reserved high bits.
        sector[44..48].copy_from_slice(&0xF000_0002u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[44..48].copy_from_slice(&2u32.to_le_bytes());

        // Backup boot sector is either absent (0) or at the FAT32-defined sector 6.
        sector[50..52].copy_from_slice(&5u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[50..52].copy_from_slice(&6u16.to_le_bytes());

        // FSInfo and backup boot references must stay inside the reserved region.
        sector[48..50].copy_from_slice(&32u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[48..50].copy_from_slice(&1u16.to_le_bytes());

        // FAT32 cluster count cannot consume reserved FAT entry values.
        sector[13] = 1;
        sector[32..36].copy_from_slice(&0xF000_0000u32.to_le_bytes());
        sector[36..40].copy_from_slice(&0x0200_0000u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[13] = 8;
        sector[32..36].copy_from_slice(&530_000u32.to_le_bytes());
        sector[36..40].copy_from_slice(&1024u32.to_le_bytes());

        // FAT capacity must cover every data cluster plus reserved entries.
        sector[36..40].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        sector[36..40].copy_from_slice(&1024u32.to_le_bytes());

        // Too few clusters for FAT32 rejected.
        sector[32..36].copy_from_slice(&131_072u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));

        // FAT12-sized data area (< 4085 clusters) rejected with otherwise consistent FAT16 fields.
        sector[17..19].copy_from_slice(&512u16.to_le_bytes());
        sector[22..24].copy_from_slice(&10u16.to_le_bytes());
        sector[32..36].copy_from_slice(&4096u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));

        // Reserved + FAT area >= total_sectors rejected independently of cluster-count thresholds.
        sector[22..24].copy_from_slice(&1024u16.to_le_bytes());
        sector[32..36].copy_from_slice(&1024u32.to_le_bytes());
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));

        // Restore valid FAT32 to test power-of-two and sector size errors.
        sector[17..19].copy_from_slice(&0u16.to_le_bytes());
        sector[22..24].copy_from_slice(&0u16.to_le_bytes());
        sector[32..36].copy_from_slice(&530_000u32.to_le_bytes());
        sector[13] = 3; // not power of two
        assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));

        sector[13] = 8;
        sector[11..13].copy_from_slice(&4096u16.to_le_bytes());
        assert_eq!(
            parse_fat_bpb(&sector),
            Err(AhciError::UnsupportedSectorSize)
        );

        // A structurally consistent FAT16 BPB remains accepted.
        let mut fat16 = [0u8; 512];
        fat16[11..13].copy_from_slice(&512u16.to_le_bytes());
        fat16[21] = 0xF8; // fixed-media descriptor
        fat16[13] = 1;
        fat16[14..16].copy_from_slice(&1u16.to_le_bytes());
        fat16[16] = 2;
        fat16[17..19].copy_from_slice(&512u16.to_le_bytes());
        fat16[19..21].copy_from_slice(&20_000u16.to_le_bytes());
        fat16[22..24].copy_from_slice(&80u16.to_le_bytes());
        fat16[510] = 0x55;
        fat16[511] = 0xAA;
        let info = parse_fat_bpb(&fat16).expect("valid FAT16 BPB");
        assert_eq!(info.root_entry_count, 512);
        assert_eq!(info.root_cluster, 0);
        assert_eq!(info.fat_size, 80);
        fat16[22..24].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(parse_fat_bpb(&fat16), Err(AhciError::InvalidBpb));
    }

    #[test]
    fn rejects_fat_bpb_field_hybrids_and_invalid_geometry() {
        let mut fat16 = [0u8; 512];
        fat16[11..13].copy_from_slice(&512u16.to_le_bytes());
        fat16[21] = 0xF8; // fixed-media descriptor
        fat16[13] = 1;
        fat16[14..16].copy_from_slice(&1u16.to_le_bytes());
        fat16[16] = 2;
        fat16[17..19].copy_from_slice(&512u16.to_le_bytes());
        fat16[19..21].copy_from_slice(&20_000u16.to_le_bytes());
        fat16[22..24].copy_from_slice(&80u16.to_le_bytes());
        fat16[510] = 0x55;
        fat16[511] = 0xAA;
        assert!(parse_fat_bpb(&fat16).is_ok());

        // FAT16 offsets 36..43 are Extended BPB fields, not BPB_FATSz32.
        fat16[36] = 0x80; // drive number
        fat16[37] = 0;
        fat16[38] = 0x29; // extended boot signature
        fat16[39..43].copy_from_slice(&0x1234_5678u32.to_le_bytes()); // volume serial
        assert!(parse_fat_bpb(&fat16).is_ok());

        // A BPB cannot advertise more than two FAT copies.
        fat16[16] = 3;
        assert_eq!(parse_fat_bpb(&fat16), Err(AhciError::InvalidBpb));

        // Zero sectors per cluster is invalid.
        fat16[16] = 2;
        fat16[13] = 0;
        assert_eq!(parse_fat_bpb(&fat16), Err(AhciError::InvalidBpb));
    }

    #[test]
    fn null_abar_and_invalid_port_rejected() {
        let mut out = [0u8; 512];
        let mut ws = AhciDmaWorkspace::new();
        // SAFETY: `abar == 0` is rejected before any MMIO access.
        assert_eq!(unsafe { find_sata_port(0) }, Err(AhciError::NullAbar));
        // SAFETY: `abar == 0`, `port >= 32`, and `lba > MAX_LBA48` are rejected before any MMIO access.
        assert_eq!(
            unsafe { read_sector_ro(0, 0, 0, &mut out, &mut ws) },
            Err(AhciError::NullAbar)
        );
        assert_eq!(
            unsafe { read_sector_ro(0x810C_4000, 32, 0, &mut out, &mut ws) },
            Err(AhciError::InvalidPort)
        );
        assert_eq!(
            unsafe { read_sector_ro(0x810C_4000, 0, MAX_LBA48 + 1, &mut out, &mut ws) },
            Err(AhciError::InvalidLba)
        );
    }

    #[test]
    fn root_dir_lba_and_find_entry_83() {
        let fat16 = FatBpbInfo {
            bytes_per_sector: 512,
            sectors_per_cluster: 16,
            reserved_sectors: 1,
            num_fats: 2,
            root_entry_count: 512,
            root_cluster: 0,
            total_sectors: 65536,
            fat_size: 16,
        };
        assert!(!fat16.is_fat32());
        assert_eq!(fat16.root_dir_lba(63), 63 + 1 + 32);

        let fat32 = FatBpbInfo {
            root_entry_count: 0,
            root_cluster: 2,
            ..fat16
        };
        assert!(fat32.is_fat32());
        assert_eq!(fat32.root_dir_lba(63), 63 + 1 + 32);

        let mut dir = [0u8; 512];
        dir[0] = 0xE5; // deleted entry
        dir[32] = 0x41; // LFN ordinal (last entry)
        dir[32 + 11] = 0x0F; // LFN entry
        dir[64..75].copy_from_slice(b"EFI        ");
        dir[64 + 11] = 0x10; // directory attr
        dir[64 + 26..64 + 28].copy_from_slice(&3u16.to_le_bytes());

        let found = find_dir_entry_83(&dir, b"EFI        ").expect("EFI entry");
        assert_eq!(found.attr, 0x10);
        assert_eq!(found.first_cluster, 3);
        assert_eq!(find_dir_entry_83(&dir, b"MISSING    "), None);
    }

    #[test]
    fn fat32_rejects_reserved_and_special_root_clusters() {
        let mut sector = [0u8; 512];
        sector[510] = 0x55;
        sector[511] = 0xAA;
        sector[11..13].copy_from_slice(&512u16.to_le_bytes()); // bytes_per_sector
        sector[13] = 1; // sectors_per_cluster
        sector[14..16].copy_from_slice(&32u16.to_le_bytes()); // reserved_sectors
        sector[16] = 2; // num_fats
        sector[17..19].copy_from_slice(&0u16.to_le_bytes()); // root_entry_count = 0 (FAT32)
        sector[21] = 0xF8; // media
        sector[32..36].copy_from_slice(&70_000u32.to_le_bytes()); // total_sectors
        sector[36..40].copy_from_slice(&600u32.to_le_bytes()); // fat_size (covers ~76800 entries)
        sector[48..50].copy_from_slice(&1u16.to_le_bytes()); // fs_info sector
        sector[50..52].copy_from_slice(&6u16.to_le_bytes()); // backup_boot sector

        // Baseline valid root cluster = 2 succeeds.
        sector[44..48].copy_from_slice(&2u32.to_le_bytes());
        assert!(parse_fat_bpb(&sector).is_ok());

        // Special/reserved/out-of-range/top-nibble-dirty root clusters must fail closed.
        for bad_rc in [
            0u32,
            1,
            0x0FFF_FFF6,
            0x0FFF_FFF7,
            0x0FFF_FFF8,
            0x0FFF_FFFF,
            0x1000_0002,
            70_000,
        ] {
            sector[44..48].copy_from_slice(&bad_rc.to_le_bytes());
            assert_eq!(parse_fat_bpb(&sector), Err(AhciError::InvalidBpb));
        }
    }
}
