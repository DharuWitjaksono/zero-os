#![no_std]

pub const PCI_CLASS_MASS_STORAGE: u8 = 0x01;
pub const PCI_SUBCLASS_SATA: u8 = 0x06;
pub const PCI_PROGIF_AHCI: u8 = 0x01;
pub const PCI_SUBCLASS_NVM: u8 = 0x08;
pub const PCI_PROGIF_NVME: u8 = 0x02;
pub const PCI_VENDOR_VIRTIO: u16 = 0x1AF4;
pub const PCI_DEVICE_VIRTIO_NET_LEGACY: u16 = 0x1000;
pub const PCI_DEVICE_VIRTIO_NET_MODERN: u16 = 0x1041;
const PCI_COMMAND_IO_SPACE: u16 = 1 << 0;
const PCI_COMMAND_BUS_MASTER: u16 = 1 << 2;

const fn enable_legacy_bus_master(command: u16) -> u16 {
    command | PCI_COMMAND_IO_SPACE | PCI_COMMAND_BUS_MASTER
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PciError {
    NullEcamBase,
    InvalidFunction,
    UnalignedOffset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageKind {
    Ahci,
    Nvme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PciFunction {
    pub bus: u8,
    pub device: u8,
    pub function: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class_code: u8,
    pub subclass: u8,
    pub prog_if: u8,
    pub bar0: u32,
    pub bar5: u32,
}

impl PciFunction {
    pub const fn storage_kind(&self) -> Option<StorageKind> {
        if self.class_code != PCI_CLASS_MASS_STORAGE {
            return None;
        }
        if self.subclass == PCI_SUBCLASS_SATA && self.prog_if == PCI_PROGIF_AHCI {
            return Some(StorageKind::Ahci);
        }
        if self.subclass == PCI_SUBCLASS_NVM && self.prog_if == PCI_PROGIF_NVME {
            return Some(StorageKind::Nvme);
        }
        None
    }

    pub const fn bar5_mmio_base(&self) -> u32 {
        self.bar5 & !0xF
    }

    pub const fn bar0_io_base(&self) -> Option<u16> {
        if (self.bar0 & 0x1) != 0 {
            Some((self.bar0 & 0xFFFC) as u16)
        } else {
            None
        }
    }

    pub const fn is_virtio_net(&self) -> bool {
        self.vendor_id == PCI_VENDOR_VIRTIO && self.device_id == PCI_DEVICE_VIRTIO_NET_LEGACY
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PciScanSummary {
    pub function_count: usize,
    pub ahci: Option<PciFunction>,
    pub nvme: Option<PciFunction>,
    pub virtio_net: Option<PciFunction>,
}

/// Compute the PCIe ECAM configuration space offset for `(bus, device, function, reg_offset)`.
///
/// # Verification Contract
/// - `requires`: `device < 32`, `function < 8`, `reg_offset < 4096`, and `reg_offset % 4 == 0`.
/// - `ensures`: returns the byte offset relative to the ECAM base address.
/// - `error`: returns `InvalidFunction` or `UnalignedOffset`.
pub const fn ecam_offset(
    bus: u8,
    device: u8,
    function: u8,
    reg_offset: u16,
) -> Result<usize, PciError> {
    if device >= 32 || function >= 8 || reg_offset >= 4096 {
        return Err(PciError::InvalidFunction);
    }
    if (reg_offset & 0x3) != 0 {
        return Err(PciError::UnalignedOffset);
    }
    let off = ((bus as usize) << 20)
        | ((device as usize) << 15)
        | ((function as usize) << 12)
        | (reg_offset as usize);
    Ok(off)
}

/// Read a 32-bit PCI configuration register via volatile MMIO (no Rust `&T` reference to MMIO).
///
/// # Safety
/// `ecam_base` must point to a mapped PCIe ECAM MMIO window valid for `(bus, device, function)`.
unsafe fn read_cfg_u32(
    ecam_base: u64,
    bus: u8,
    device: u8,
    function: u8,
    reg_offset: u16,
) -> Result<u32, PciError> {
    let off = ecam_offset(bus, device, function, reg_offset)?;
    let addr = ecam_base.wrapping_add(off as u64) as *const u32;
    // SAFETY: Caller guarantees ECAM MMIO window is mapped; read_volatile avoids UB from
    // creating Rust references to device memory.
    Ok(core::ptr::read_volatile(addr))
}

/// Enable PCI I/O Space (`bit 0`) and Bus Mastering (`bit 2`) for legacy I/O DMA devices.
/// Writes only the 16-bit Command register so PCI Status W1C bits are never echoed back.
///
/// # Safety
/// `ecam_base` must point to a mapped PCIe ECAM MMIO window valid for `(bus, device, function)`.
pub unsafe fn enable_bus_master(
    ecam_base: u64,
    bus: u8,
    device: u8,
    function: u8,
) -> Result<(), PciError> {
    if ecam_base == 0 {
        return Err(PciError::NullEcamBase);
    }
    let off = ecam_offset(bus, device, function, 0x04)?;
    let addr = ecam_base.wrapping_add(off as u64) as *mut u16;
    // SAFETY: Caller guarantees this ECAM Command register is mapped and aligned.
    let command = core::ptr::read_volatile(addr);
    // SAFETY: A 16-bit write targets only PCI Command; the adjacent Status W1C bits are untouched.
    core::ptr::write_volatile(addr, enable_legacy_bus_master(command));
    Ok(())
}

/// Scan PCIe Bus 0 via ECAM volatile MMIO reads and locate AHCI / NVMe storage controllers.
///
/// # Safety
/// `ecam_base` must come from a validated ACPI `MCFG` entry and be identity-mapped readable.
pub unsafe fn scan_bus0(ecam_base: u64) -> Result<PciScanSummary, PciError> {
    if ecam_base == 0 {
        return Err(PciError::NullEcamBase);
    }

    let mut function_count = 0usize;
    let mut ahci = None;
    let mut nvme = None;
    let mut virtio_net = None;

    for device in 0u8..32 {
        for function in 0u8..8 {
            let id_reg = read_cfg_u32(ecam_base, 0, device, function, 0x00)?;
            let vendor_id = (id_reg & 0xFFFF) as u16;
            if vendor_id == 0xFFFF {
                if function == 0 {
                    break;
                }
                continue;
            }

            let device_id = (id_reg >> 16) as u16;
            let class_reg = read_cfg_u32(ecam_base, 0, device, function, 0x08)?;
            let prog_if = ((class_reg >> 8) & 0xFF) as u8;
            let subclass = ((class_reg >> 16) & 0xFF) as u8;
            let class_code = ((class_reg >> 24) & 0xFF) as u8;
            let bar0 = read_cfg_u32(ecam_base, 0, device, function, 0x10)?;
            let bar5 = read_cfg_u32(ecam_base, 0, device, function, 0x24)?;

            let info = PciFunction {
                bus: 0,
                device,
                function,
                vendor_id,
                device_id,
                class_code,
                subclass,
                prog_if,
                bar0,
                bar5,
            };
            function_count += 1;

            match info.storage_kind() {
                Some(StorageKind::Ahci) if ahci.is_none() => ahci = Some(info),
                Some(StorageKind::Nvme) if nvme.is_none() => nvme = Some(info),
                _ => {}
            }
            if info.is_virtio_net() && virtio_net.is_none() {
                virtio_net = Some(info);
            }

            if function == 0 {
                let hdr_reg = read_cfg_u32(ecam_base, 0, device, 0, 0x0C)?;
                let header_type = ((hdr_reg >> 16) & 0xFF) as u8;
                if (header_type & 0x80) == 0 {
                    break;
                }
            }
        }
    }

    Ok(PciScanSummary {
        function_count,
        ahci,
        nvme,
        virtio_net,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecam_offset_valid_and_rejects_invalid_args() {
        assert_eq!(ecam_offset(0, 0, 0, 0), Ok(0));
        // Q35 ICH9 AHCI is at 00:1f.2, BAR5 at 0x24.
        assert_eq!(
            ecam_offset(0, 0x1F, 2, 0x24),
            Ok((0x1F << 15) | (2 << 12) | 0x24)
        );
        assert_eq!(ecam_offset(0, 32, 0, 0), Err(PciError::InvalidFunction));
        assert_eq!(ecam_offset(0, 0, 8, 0), Err(PciError::InvalidFunction));
        assert_eq!(ecam_offset(0, 0, 0, 0x02), Err(PciError::UnalignedOffset));
    }

    #[test]
    fn detects_ahci_and_nvme_storage_classes() {
        let ahci = PciFunction {
            bus: 0,
            device: 0x1F,
            function: 2,
            vendor_id: 0x8086,
            device_id: 0x2922,
            class_code: PCI_CLASS_MASS_STORAGE,
            subclass: PCI_SUBCLASS_SATA,
            prog_if: PCI_PROGIF_AHCI,
            bar0: 0,
            bar5: 0xFEBD_0000,
        };
        assert_eq!(ahci.storage_kind(), Some(StorageKind::Ahci));
        assert_eq!(ahci.bar5_mmio_base(), 0xFEBD_0000);

        let nvme = PciFunction {
            subclass: PCI_SUBCLASS_NVM,
            prog_if: PCI_PROGIF_NVME,
            ..ahci
        };
        assert_eq!(nvme.storage_kind(), Some(StorageKind::Nvme));

        let other = PciFunction {
            class_code: 0x03, // Display
            ..ahci
        };
        assert_eq!(other.storage_kind(), None);
    }

    #[test]
    fn detects_only_the_legacy_virtio_net_driver_supports() {
        let legacy = PciFunction {
            bus: 0,
            device: 2,
            function: 0,
            vendor_id: PCI_VENDOR_VIRTIO,
            device_id: PCI_DEVICE_VIRTIO_NET_LEGACY,
            class_code: 0x02,
            subclass: 0x00,
            prog_if: 0x00,
            bar0: 0xC001, // I/O space BAR at 0xC000
            bar5: 0,
        };
        assert!(legacy.is_virtio_net());
        assert_eq!(legacy.bar0_io_base(), Some(0xC000));

        let modern = PciFunction {
            device_id: PCI_DEVICE_VIRTIO_NET_MODERN,
            bar0: 0xFE00_0000, // MMIO BAR
            ..legacy
        };
        assert!(!modern.is_virtio_net());
        assert_eq!(modern.bar0_io_base(), None);

        let block = PciFunction {
            device_id: 0x1001,
            ..legacy
        };
        assert!(!block.is_virtio_net());
    }

    #[test]
    fn null_ecam_base_rejected() {
        // SAFETY: Passing 0 triggers an immediate error before any pointer dereference.
        let res = unsafe { scan_bus0(0) };
        assert_eq!(res, Err(PciError::NullEcamBase));
    }

    #[test]
    fn legacy_bus_master_sets_only_the_command_bits_needed_by_io_bar() {
        let command = PCI_COMMAND_IO_SPACE;
        let enabled = enable_legacy_bus_master(command);
        assert_eq!(enabled, 0x0005);
        assert_eq!(enabled & !0x0005, 0);
    }
}
