#![no_std]

//! Minimal clean-room VirtIO-net (legacy PCI I/O BAR0) probe library.
//!
//! DMA note: Virtqueue descriptor/avail/used rings (next step) assume identity-mapped
//! RAM below 4 GiB and must use `read_volatile` / `write_volatile` with explicit
//! `fence(Ordering::SeqCst/Release/Acquire)` — never overlapping `&mut [u8]` aliases
//! while a descriptor is owned by the device. IOMMU isolation is required before
//! moving this driver into user space.

pub const VIRTIO_VENDOR_ID: u16 = 0x1AF4;
pub const VIRTIO_NET_DEVICE_ID_LEGACY: u16 = 0x1000;
pub const VIRTIO_NET_DEVICE_ID_MODERN: u16 = 0x1041;

// Legacy VirtIO-PCI I/O BAR0 register offsets (VirtIO 1.0 §4.1.4.8 / 0.9.5).
pub const REG_DEVICE_FEATURES: u16 = 0x00;
pub const REG_GUEST_FEATURES: u16 = 0x04;
pub const REG_QUEUE_ADDR: u16 = 0x08;
pub const REG_QUEUE_SIZE: u16 = 0x0C;
pub const REG_QUEUE_SELECT: u16 = 0x0E;
pub const REG_QUEUE_NOTIFY: u16 = 0x10;
pub const REG_DEVICE_STATUS: u16 = 0x12;
pub const REG_ISR_STATUS: u16 = 0x13;
pub const REG_NET_MAC: u16 = 0x14;

pub const VIRTIO_STATUS_RESET: u8 = 0x00;
pub const VIRTIO_STATUS_ACKNOWLEDGE: u8 = 0x01;
pub const VIRTIO_STATUS_DRIVER: u8 = 0x02;
pub const VIRTIO_STATUS_FEATURES_OK: u8 = 0x08;
pub const VIRTIO_STATUS_DRIVER_OK: u8 = 0x04;

pub const VIRTIO_NET_F_MAC: u32 = 1 << 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VirtioNetError {
    InvalidIoBase,
    UnsupportedDevice,
    MacNotAdvertised,
    InvalidMac,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacAddress(pub [u8; 6]);

impl MacAddress {
    /// Rejects all-zero and broadcast MAC addresses.
    pub const fn is_valid(&self) -> bool {
        let b = self.0;
        let all_zero = b[0] == 0 && b[1] == 0 && b[2] == 0 && b[3] == 0 && b[4] == 0 && b[5] == 0;
        let broadcast = b[0] == 0xFF
            && b[1] == 0xFF
            && b[2] == 0xFF
            && b[3] == 0xFF
            && b[4] == 0xFF
            && b[5] == 0xFF;
        !all_zero && !broadcast
    }
}

#[inline]
pub const fn is_virtio_net_id(vendor_id: u16, device_id: u16) -> bool {
    vendor_id == VIRTIO_VENDOR_ID
        && (device_id == VIRTIO_NET_DEVICE_ID_LEGACY || device_id == VIRTIO_NET_DEVICE_ID_MODERN)
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn inb(port: u16) -> u8 {
    let val: u8;
    core::arch::asm!("in al, dx", in("dx") port, out("al") val, options(nomem, nostack, preserves_flags));
    val
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn inl(port: u16) -> u32 {
    let val: u32;
    core::arch::asm!("in eax, dx", in("dx") port, out("eax") val, options(nomem, nostack, preserves_flags));
    val
}

#[cfg(all(target_arch = "x86_64", target_os = "none"))]
#[inline]
unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

/// Reset a legacy VirtIO-net PCI device, acknowledge it, verify `VIRTIO_NET_F_MAC`,
/// and read its 6-byte hardware MAC address from I/O BAR0 (`+0x14..+0x19`).
///
/// # Safety
/// `io_base` must be the valid PCI I/O BAR0 base address of a legacy VirtIO-net device.
#[cfg(all(target_arch = "x86_64", target_os = "none"))]
pub unsafe fn probe_legacy_mac_io(io_base: u16) -> Result<(MacAddress, u32), VirtioNetError> {
    if io_base == 0 || (io_base & 0x3) != 0 {
        return Err(VirtioNetError::InvalidIoBase);
    }

    // Reset device, then advertise ACKNOWLEDGE | DRIVER.
    outb(io_base + REG_DEVICE_STATUS, VIRTIO_STATUS_RESET);
    outb(
        io_base + REG_DEVICE_STATUS,
        VIRTIO_STATUS_ACKNOWLEDGE | VIRTIO_STATUS_DRIVER,
    );

    let features = inl(io_base + REG_DEVICE_FEATURES);
    if (features & VIRTIO_NET_F_MAC) == 0 {
        return Err(VirtioNetError::MacNotAdvertised);
    }

    let mut mac = [0u8; 6];
    let mut i = 0usize;
    while i < 6 {
        mac[i] = inb(io_base + REG_NET_MAC + i as u16);
        i += 1;
    }
    let addr = MacAddress(mac);
    if !addr.is_valid() {
        return Err(VirtioNetError::InvalidMac);
    }
    Ok((addr, features))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_legacy_and_modern_virtio_net_ids() {
        assert!(is_virtio_net_id(0x1AF4, 0x1000));
        assert!(is_virtio_net_id(0x1AF4, 0x1041));
        assert!(!is_virtio_net_id(0x1AF4, 0x1001)); // block
        assert!(!is_virtio_net_id(0x8086, 0x1000)); // e1000
    }

    #[test]
    fn validates_mac_addresses() {
        assert!(MacAddress([0x52, 0x54, 0x00, 0x12, 0x34, 0x56]).is_valid());
        assert!(!MacAddress([0x00; 6]).is_valid());
        assert!(!MacAddress([0xFF; 6]).is_valid());
    }
}
