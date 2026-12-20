use ahci::{
    find_sata_port, parse_fat_bpb, parse_mbr_first_partition, read_sector_ro, AhciDmaWorkspace,
    FatBpbInfo,
};

static mut DMA_WS: AhciDmaWorkspace = AhciDmaWorkspace::new();

pub fn run_ahci_ro_test(abar: u64) -> (u8, u64, FatBpbInfo) {
    // SAFETY: `abar` comes from PCIe BAR5 (00:1f.2) inside the kernel's 4 GiB identity map,
    // and `DMA_WS` is accessed exclusively on BSP during early single-threaded boot self-test.
    let port = unsafe { find_sata_port(abar) }.expect("no active SATA ATA port found");
    let mut sector = [0u8; 512];
    let ws = unsafe { &mut *core::ptr::addr_of_mut!(DMA_WS) };
    unsafe { read_sector_ro(abar, port, 0, &mut sector, ws) }.expect("AHCI LBA 0 read failed");

    let (lba, bpb) = if let Ok(info) = parse_fat_bpb(&sector) {
        (0u64, info)
    } else {
        let part_lba = parse_mbr_first_partition(&sector)
            .expect("LBA 0 has no FAT BPB or MBR partition") as u64;
        unsafe { read_sector_ro(abar, port, part_lba, &mut sector, ws) }
            .expect("AHCI FAT VBR read failed");
        let info = parse_fat_bpb(&sector).expect("FAT partition VBR BPB parse failed");
        (part_lba, info)
    };
    (port, lba, bpb)
}
