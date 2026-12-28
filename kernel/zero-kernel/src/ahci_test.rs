use ahci::{
    find_dir_entry_83, find_sata_port, parse_fat_bpb, parse_mbr_first_partition_extent,
    read_sector_ro, AhciDmaWorkspace, FatBpbInfo,
};

static mut DMA_WS: AhciDmaWorkspace = AhciDmaWorkspace::new();

pub fn run_ahci_ro_test(abar: u64) -> (u8, u64, FatBpbInfo, bool) {
    // SAFETY: `abar` comes from PCIe BAR5 (00:1f.2) inside the kernel's 4 GiB identity map,
    // and `DMA_WS` is accessed exclusively on BSP during early single-threaded boot self-test.
    let port = unsafe { find_sata_port(abar) }.expect("no active SATA ATA port found");
    let mut sector = [0u8; 512];
    let ws = unsafe { &mut *core::ptr::addr_of_mut!(DMA_WS) };
    unsafe { read_sector_ro(abar, port, 0, &mut sector, ws) }.expect("AHCI LBA 0 read failed");

    let (lba, bpb, partition_sectors) = if let Ok(info) = parse_fat_bpb(&sector) {
        (0u64, info, info.total_sectors as u64)
    } else {
        let partition = parse_mbr_first_partition_extent(&sector)
            .expect("LBA 0 has no FAT BPB or MBR partition");
        let part_lba = partition.lba_start as u64;
        unsafe { read_sector_ro(abar, port, part_lba, &mut sector, ws) }
            .expect("AHCI FAT VBR read failed");
        let info = parse_fat_bpb(&sector).expect("FAT partition VBR BPB parse failed");
        assert!(
            info.total_sectors <= partition.sector_count,
            "FAT BPB volume extends beyond its MBR partition"
        );
        (part_lba, info, partition.sector_count as u64)
    };

    let partition_end = lba
        .checked_add(partition_sectors)
        .expect("AHCI partition LBA extent overflow");
    let volume_end = lba
        .checked_add(bpb.total_sectors as u64)
        .expect("FAT BPB volume LBA extent overflow");
    assert!(
        volume_end <= partition_end,
        "FAT volume exceeds partition extent"
    );

    let root_lba = bpb.root_dir_lba(lba);
    assert!(
        root_lba < volume_end,
        "FAT root directory starts outside the declared volume"
    );
    unsafe { read_sector_ro(abar, port, root_lba, &mut sector, ws) }
        .expect("AHCI FAT root directory read failed");
    let efi_entry = find_dir_entry_83(&sector, b"EFI        ");
    let efi_is_dir = efi_entry.is_some_and(|e| (e.attr & 0x10) != 0);
    assert!(efi_is_dir, "EFI directory not found in FAT root directory");
    (port, lba, bpb, efi_is_dir)
}
