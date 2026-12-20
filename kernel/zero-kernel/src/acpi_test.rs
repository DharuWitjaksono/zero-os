use acpi::{scan_from_rsdp, AcpiSummary};

pub fn run_acpi_self_test(rsdp_addr: u64) -> AcpiSummary {
    let summary = unsafe { scan_from_rsdp(rsdp_addr) }.expect("ACPI RSDP scan failed");
    assert!(summary.table_count >= 1);
    summary
}
