use cap::{CapError, CapTable, KernelObjectId, ObjectKind, Rights};
use shm::{ShmError, ShmPage, SECTOR_SIZE_512};

// Aligned 4 KiB page placed in .bss (no stack bloat).
static mut SHM_TEST_PAGE: ShmPage = ShmPage::new(KernelObjectId(0x5401));

pub fn run_shm_self_test() -> (usize, bool, bool) {
    let mut table = CapTable::<8>::new();
    let rw = table
        .insert(
            KernelObjectId(0x5401),
            ObjectKind::Vmo,
            Rights::READ.union(Rights::WRITE).union(Rights::DUPLICATE),
        )
        .expect("SHM rw handle insert failed");
    let ro = table
        .duplicate(rw, Rights::READ)
        .expect("SHM ro duplicate failed");

    let sector = [0x5Au8; SECTOR_SIZE_512];
    let mut out = [0u8; SECTOR_SIZE_512];

    // SAFETY: Single-threaded kernel boot self-test has exclusive access to SHM_TEST_PAGE.
    let (written, ro_denied, oob_denied) = unsafe {
        let page = &mut *core::ptr::addr_of_mut!(SHM_TEST_PAGE);
        let (off, len) = page
            .validate_sector_window(512, SECTOR_SIZE_512)
            .expect("SHM sector window invalid");
        let w = page
            .write_checked(&table, rw, off, &sector)
            .expect("SHM write failed");
        let r = page
            .read_checked(&table, ro, off, &mut out)
            .expect("SHM read failed");
        assert_eq!(w, len);
        assert_eq!(r, len);
        assert_eq!(out, sector);

        let ro_denied = matches!(
            page.write_checked(&table, ro, 0, &sector),
            Err(ShmError::Cap(CapError::AccessDenied))
        );
        let oob_denied = matches!(
            page.write_checked(&table, rw, 4096 - 4, &[0u8; 8]),
            Err(ShmError::OutOfBounds)
        );
        (w, ro_denied, oob_denied)
    };

    assert!(ro_denied && oob_denied);
    (written, ro_denied, oob_denied)
}
