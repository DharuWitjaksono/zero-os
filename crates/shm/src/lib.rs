#![no_std]
#![forbid(unsafe_code)]

use cap::{CapError, CapTable, Handle, KernelObjectId, ObjectKind, Rights};

pub use zero_abi::{
    AbiError, ShmHeader, ABI_PROTOCOL_VERSION, SECTOR_SIZE_512, SHM_MAGIC, SHM_PAGE_SIZE,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShmError {
    OutOfBounds,
    InvalidOffset,
    LengthOverflow,
    ObjectMismatch,
    WrongObjectKind,
    InvalidObjectId,
    Cap(CapError),
}

impl From<CapError> for ShmError {
    fn from(err: CapError) -> Self {
        Self::Cap(err)
    }
}

/// Fixed 4 KiB page-aligned shared memory region (VMO) for bulk IPC > 256 B
/// (e.g., 512 B disk sectors and 4 KiB storage blocks).
#[repr(C, align(4096))]
pub struct ShmPage {
    object_id: KernelObjectId,
    bytes: [u8; SHM_PAGE_SIZE],
}

const _: () = assert!(core::mem::align_of::<ShmPage>() == SHM_PAGE_SIZE);

impl ShmPage {
    pub const fn new(object_id: KernelObjectId) -> Self {
        Self {
            object_id,
            bytes: [0u8; SHM_PAGE_SIZE],
        }
    }

    pub const fn object_id(&self) -> KernelObjectId {
        self.object_id
    }

    pub const fn capacity(&self) -> usize {
        SHM_PAGE_SIZE
    }

    fn verify_handle<const MAX_HANDLES: usize>(
        &self,
        table: &CapTable<MAX_HANDLES>,
        handle: Handle,
        required: Rights,
    ) -> Result<(), ShmError> {
        if self.object_id.0 == 0 {
            return Err(ShmError::InvalidObjectId);
        }
        let (obj_id, kind, _) = table.resolve(handle, required)?;
        if kind != ObjectKind::Vmo {
            return Err(ShmError::WrongObjectKind);
        }
        if obj_id != self.object_id {
            return Err(ShmError::ObjectMismatch);
        }
        Ok(())
    }

    /// Write bulk payload bytes into the shared memory page after verifying `Rights::WRITE`.
    ///
    /// # Verification Contract
    /// - `requires`: `handle` is a live `ObjectKind::Vmo` handle matching `self.object_id`
    ///   with `Rights::WRITE`, and `offset + src.len() <= SHM_PAGE_SIZE`.
    /// - `ensures`: copies `src` into `self.bytes[offset..offset + src.len()]` with no heap.
    /// - `error`: returns `InvalidObjectId`, `Cap(_)`, `WrongObjectKind`, `ObjectMismatch`,
    ///   `LengthOverflow`, or `OutOfBounds`.
    pub fn write_checked<const MAX_HANDLES: usize>(
        &mut self,
        table: &CapTable<MAX_HANDLES>,
        handle: Handle,
        offset: usize,
        src: &[u8],
    ) -> Result<usize, ShmError> {
        self.verify_handle(table, handle, Rights::WRITE)?;
        let end = offset
            .checked_add(src.len())
            .ok_or(ShmError::LengthOverflow)?;
        if end > SHM_PAGE_SIZE {
            return Err(ShmError::OutOfBounds);
        }
        self.bytes[offset..end].copy_from_slice(src);
        Ok(src.len())
    }

    /// Read bulk payload bytes from the shared memory page after verifying `Rights::READ`.
    ///
    /// # Verification Contract
    /// - `requires`: `handle` is a live `ObjectKind::Vmo` handle matching `self.object_id`
    ///   with `Rights::READ`, and `offset + dst.len() <= SHM_PAGE_SIZE`.
    /// - `ensures`: copies `self.bytes[offset..offset + dst.len()]` into `dst`.
    /// - `error`: returns `InvalidObjectId`, `Cap(_)`, `WrongObjectKind`, `ObjectMismatch`,
    ///   `LengthOverflow`, or `OutOfBounds`.
    pub fn read_checked<const MAX_HANDLES: usize>(
        &self,
        table: &CapTable<MAX_HANDLES>,
        handle: Handle,
        offset: usize,
        dst: &mut [u8],
    ) -> Result<usize, ShmError> {
        self.verify_handle(table, handle, Rights::READ)?;
        let end = offset
            .checked_add(dst.len())
            .ok_or(ShmError::LengthOverflow)?;
        if end > SHM_PAGE_SIZE {
            return Err(ShmError::OutOfBounds);
        }
        dst.copy_from_slice(&self.bytes[offset..end]);
        Ok(dst.len())
    }

    /// Verify a 512-byte sector-aligned window is valid and return its `(offset, len)` descriptor
    /// suitable for passing inside a compact HIPC `0x100` control message.
    ///
    /// # Verification Contract
    /// - `requires`: `offset % SECTOR_SIZE_512 == 0` and `offset + len <= SHM_PAGE_SIZE`.
    /// - `ensures`: returns a validated descriptor `(offset, len)` for zero-copy HIPC signaling.
    /// - `error`: returns `InvalidOffset`, `LengthOverflow`, or `OutOfBounds`.
    pub fn validate_sector_window(
        &self,
        offset: usize,
        len: usize,
    ) -> Result<(usize, usize), ShmError> {
        if !offset.is_multiple_of(SECTOR_SIZE_512) {
            return Err(ShmError::InvalidOffset);
        }
        let end = offset.checked_add(len).ok_or(ShmError::LengthOverflow)?;
        if end > SHM_PAGE_SIZE {
            return Err(ShmError::OutOfBounds);
        }
        Ok((offset, len))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::align_of;

    #[test]
    fn vmo_bulk_512_and_4096_roundtrip_with_attenuation() {
        assert_eq!(align_of::<ShmPage>(), SHM_PAGE_SIZE);
        let mut table = CapTable::<8>::new();
        let mut page = ShmPage::new(KernelObjectId(0x5001));

        let rw = table
            .insert(
                KernelObjectId(0x5001),
                ObjectKind::Vmo,
                Rights::READ.union(Rights::WRITE).union(Rights::DUPLICATE),
            )
            .unwrap();
        let ro = table.duplicate(rw, Rights::READ).unwrap();

        let sector = [0xA5u8; SECTOR_SIZE_512];
        let (off, len) = page.validate_sector_window(512, SECTOR_SIZE_512).unwrap();
        assert_eq!(page.write_checked(&table, rw, off, &sector), Ok(len));

        let mut out = [0u8; SECTOR_SIZE_512];
        assert_eq!(page.read_checked(&table, ro, off, &mut out), Ok(len));
        assert_eq!(out, sector);

        // Read-only attenuated handle cannot write.
        assert_eq!(
            page.write_checked(&table, ro, 0, &sector),
            Err(ShmError::Cap(CapError::AccessDenied))
        );
    }

    #[test]
    fn rejects_wrong_object_kind_mismatch_and_stale_handle() {
        let mut table = CapTable::<8>::new();
        let mut page = ShmPage::new(KernelObjectId(10));

        let wrong_obj = table
            .insert(KernelObjectId(11), ObjectKind::Vmo, Rights::WRITE)
            .unwrap();
        let wrong_kind = table
            .insert(KernelObjectId(10), ObjectKind::Channel, Rights::WRITE)
            .unwrap();
        let valid = table
            .insert(KernelObjectId(10), ObjectKind::Vmo, Rights::WRITE)
            .unwrap();

        assert_eq!(
            page.write_checked(&table, wrong_obj, 0, b"hi"),
            Err(ShmError::ObjectMismatch)
        );
        assert_eq!(
            page.write_checked(&table, wrong_kind, 0, b"hi"),
            Err(ShmError::WrongObjectKind)
        );

        table.close(valid).unwrap();
        assert_eq!(
            page.write_checked(&table, valid, 0, b"hi"),
            Err(ShmError::Cap(CapError::StaleHandle))
        );
    }

    #[test]
    fn rejects_bounds_overflow_and_unaligned_sector_window() {
        let mut table = CapTable::<4>::new();
        let mut page = ShmPage::new(KernelObjectId(77));
        let rw = table
            .insert(
                KernelObjectId(77),
                ObjectKind::Vmo,
                Rights::READ.union(Rights::WRITE),
            )
            .unwrap();

        assert_eq!(
            page.write_checked(&table, rw, SHM_PAGE_SIZE - 2, b"abcd"),
            Err(ShmError::OutOfBounds)
        );
        assert_eq!(
            page.write_checked(&table, rw, usize::MAX, b"a"),
            Err(ShmError::LengthOverflow)
        );
        assert_eq!(
            page.validate_sector_window(128, 512),
            Err(ShmError::InvalidOffset)
        );
        assert_eq!(
            page.validate_sector_window(4096, 512),
            Err(ShmError::OutOfBounds)
        );
    }

    #[test]
    fn rejects_zero_object_id_on_read_and_write() {
        let mut table = CapTable::<2>::new();
        let mut page = ShmPage::new(KernelObjectId(0));
        let rw = table
            .insert(
                KernelObjectId(1),
                ObjectKind::Vmo,
                Rights::READ.union(Rights::WRITE),
            )
            .unwrap();
        let mut out = [0u8; 4];

        assert_eq!(
            page.write_checked(&table, rw, 0, b"test"),
            Err(ShmError::InvalidObjectId)
        );
        assert_eq!(
            page.read_checked(&table, rw, 0, &mut out),
            Err(ShmError::InvalidObjectId)
        );
    }
}
