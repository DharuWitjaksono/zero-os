use pci::{scan_bus0, PciScanSummary};

pub fn run_pci_self_test(ecam_base: u64) -> PciScanSummary {
    // SAFETY: ecam_base originates from the checksum-verified ACPI MCFG table and lies inside
    // the kernel's 4 GiB identity map.
    let summary = unsafe { scan_bus0(ecam_base) }.expect("PCIe ECAM Bus 0 scan failed");
    assert!(summary.function_count >= 1);
    summary
}
