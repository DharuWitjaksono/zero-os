#![no_std]

use core::slice;

pub const RSDP_SIGNATURE: &[u8; 8] = b"RSD PTR ";
pub const RSDP_V1_LEN: usize = 20;
pub const RSDP_V2_MIN_LEN: usize = 36;
pub const SDT_HEADER_LEN: usize = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcpiError {
    NullAddress,
    Truncated,
    InvalidSignature,
    InvalidChecksum,
    InvalidLength,
    UnsupportedRootTable,
    UnsupportedLocalApicAddress,
    UnsupportedX2Apic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RsdpInfo {
    pub revision: u8,
    pub oem_id: [u8; 6],
    pub rsdt_addr: u32,
    pub xsdt_addr: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SdtHeader {
    pub signature: [u8; 4],
    pub length: u32,
    pub revision: u8,
    pub checksum: u8,
}

// xAPIC IDs are 8-bit, so at most 256 distinct processor IDs can exist.
pub const MAX_LOCAL_APICS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MadtSummary {
    pub local_apic_addr: u32,
    pub flags: u32,
    pub local_apic_count: usize,
    pub local_apic_ids: [u8; MAX_LOCAL_APICS],
    pub io_apic_count: usize,
    pub io_apic_addr: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McfgEntry {
    pub base_addr: u64,
    pub segment_group: u16,
    pub start_bus: u8,
    pub end_bus: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcpiSummary {
    pub revision: u8,
    pub table_count: usize,
    pub madt: Option<MadtSummary>,
    pub mcfg: Option<McfgEntry>,
    pub has_fadt: bool,
}

/// Compute ACPI 8-bit wrapping sum checksum. Valid tables sum to `0`.
pub fn checksum_valid(bytes: &[u8]) -> bool {
    bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b)) == 0
}

fn read_u16_le(bytes: &[u8], off: usize) -> Result<u16, AcpiError> {
    let slice = bytes.get(off..off + 2).ok_or(AcpiError::Truncated)?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Result<u32, AcpiError> {
    let slice = bytes.get(off..off + 4).ok_or(AcpiError::Truncated)?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64_le(bytes: &[u8], off: usize) -> Result<u64, AcpiError> {
    let slice = bytes.get(off..off + 8).ok_or(AcpiError::Truncated)?;
    Ok(u64::from_le_bytes([
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ]))
}

/// Parse and checksum-validate an ACPI RSDP v1 or v2 structure.
///
/// # Verification Contract
/// - `requires`: `bytes.len() >= 20` (v1) or `bytes.len() >= length >= 36` (v2).
/// - `ensures`: signature matches `b"RSD PTR "`, v1 (and v2 when `revision >= 2`) checksums
///   sum to 0 mod 256, and returns parsed root table addresses.
/// - `error`: returns `Truncated`, `InvalidSignature`, `InvalidChecksum`, or `InvalidLength`.
pub fn parse_rsdp_bytes(bytes: &[u8]) -> Result<RsdpInfo, AcpiError> {
    if bytes.len() < RSDP_V1_LEN {
        return Err(AcpiError::Truncated);
    }
    if &bytes[0..8] != RSDP_SIGNATURE {
        return Err(AcpiError::InvalidSignature);
    }
    if !checksum_valid(&bytes[0..RSDP_V1_LEN]) {
        return Err(AcpiError::InvalidChecksum);
    }

    let mut oem_id = [0u8; 6];
    oem_id.copy_from_slice(&bytes[9..15]);
    let revision = bytes[15];
    let rsdt_addr = read_u32_le(bytes, 16)?;

    let xsdt_addr = if revision >= 2 {
        if bytes.len() < RSDP_V2_MIN_LEN {
            return Err(AcpiError::Truncated);
        }
        let len = read_u32_le(bytes, 20)? as usize;
        if len < RSDP_V2_MIN_LEN {
            return Err(AcpiError::InvalidLength);
        }
        let full = bytes.get(0..len).ok_or(AcpiError::Truncated)?;
        if !checksum_valid(full) {
            return Err(AcpiError::InvalidChecksum);
        }
        Some(read_u64_le(bytes, 24)?)
    } else {
        None
    };

    Ok(RsdpInfo {
        revision,
        oem_id,
        rsdt_addr,
        xsdt_addr,
    })
}

/// Parse and checksum-validate a generic ACPI SDT header (36 bytes).
///
/// # Verification Contract
/// - `requires`: `bytes.len() >= 36` and `bytes.len() >= header.length`.
/// - `ensures`: table length is `>= 36` and the full table checksum is 0 mod 256.
/// - `error`: returns `Truncated`, `InvalidLength`, or `InvalidChecksum`.
pub fn parse_sdt_header(bytes: &[u8]) -> Result<SdtHeader, AcpiError> {
    if bytes.len() < SDT_HEADER_LEN {
        return Err(AcpiError::Truncated);
    }
    let mut signature = [0u8; 4];
    signature.copy_from_slice(&bytes[0..4]);
    let length = read_u32_le(bytes, 4)?;
    let revision = bytes[8];
    let checksum = bytes[9];
    let len = length as usize;
    if len < SDT_HEADER_LEN {
        return Err(AcpiError::InvalidLength);
    }
    let full = bytes.get(0..len).ok_or(AcpiError::Truncated)?;
    if !checksum_valid(full) {
        return Err(AcpiError::InvalidChecksum);
    }
    Ok(SdtHeader {
        signature,
        length,
        revision,
        checksum,
    })
}

/// Parse the MADT (`APIC`) table payload for Local APIC and I/O APIC counts.
///
/// # Verification Contract
/// - `requires`: valid SDT bytes with signature `b"APIC"` and `length >= 44`.
/// - `ensures`: walks variable-length entries without reading past `header.length`.
/// - `error`: returns `InvalidSignature`, `InvalidLength`, `Truncated`, or `InvalidChecksum`.
pub fn parse_madt_bytes(bytes: &[u8]) -> Result<MadtSummary, AcpiError> {
    let hdr = parse_sdt_header(bytes)?;
    if &hdr.signature != b"APIC" {
        return Err(AcpiError::InvalidSignature);
    }
    let len = hdr.length as usize;
    if len < SDT_HEADER_LEN + 8 {
        return Err(AcpiError::InvalidLength);
    }
    let mut local_apic_addr = read_u32_le(bytes, SDT_HEADER_LEN)?;
    let flags = read_u32_le(bytes, SDT_HEADER_LEN + 4)?;

    let mut off = SDT_HEADER_LEN + 8;
    let mut local_apic_count = 0usize;
    let mut local_apic_ids = [0u8; MAX_LOCAL_APICS];
    let mut io_apic_count = 0usize;
    let mut io_apic_addr = 0u32;

    while off < len {
        if off + 2 > len {
            return Err(AcpiError::Truncated);
        }
        let entry_type = bytes[off];
        let entry_len = bytes[off + 1] as usize;
        if entry_len < 2 || off + entry_len > len {
            return Err(AcpiError::InvalidLength);
        }
        match entry_type {
            // Processor Local APIC (enabled or online-capable)
            0 => {
                if entry_len < 8 {
                    return Err(AcpiError::InvalidLength);
                }
                let proc_flags = read_u32_le(bytes, off + 4)?;
                if (proc_flags & 0x3) != 0 {
                    if local_apic_count == MAX_LOCAL_APICS {
                        // More than 256 enabled/online-capable xAPIC entries cannot be
                        // represented by unique 8-bit APIC IDs; reject instead of truncating.
                        return Err(AcpiError::InvalidLength);
                    }
                    local_apic_ids[local_apic_count] = bytes[off + 3];
                    local_apic_count += 1;
                }
            }
            // I/O APIC
            1 => {
                if entry_len < 12 {
                    return Err(AcpiError::InvalidLength);
                }
                if io_apic_count == 0 {
                    io_apic_addr = read_u32_le(bytes, off + 4)?;
                }
                io_apic_count += 1;
            }
            // Local APIC Address Override (ACPI §5.2.12.8)
            5 => {
                if entry_len < 12 {
                    return Err(AcpiError::InvalidLength);
                }
                let override_addr = read_u64_le(bytes, off + 4)?;
                if override_addr == 0
                    || (override_addr & 0xFFF) != 0
                    || override_addr > u32::MAX as u64
                {
                    return Err(AcpiError::UnsupportedLocalApicAddress);
                }
                local_apic_addr = override_addr as u32;
            }
            // Processor Local x2APIC (ACPI §5.2.12.12)
            9 => {
                if entry_len < 16 {
                    return Err(AcpiError::InvalidLength);
                }
                let x2apic_id = read_u32_le(bytes, off + 4)?;
                let proc_flags = read_u32_le(bytes, off + 8)?;
                if (proc_flags & 0x3) != 0 {
                    if x2apic_id > u8::MAX as u32 {
                        return Err(AcpiError::UnsupportedX2Apic);
                    }
                    let apic_id = x2apic_id as u8;
                    if !local_apic_ids[..local_apic_count].contains(&apic_id) {
                        if local_apic_count == MAX_LOCAL_APICS {
                            return Err(AcpiError::InvalidLength);
                        }
                        local_apic_ids[local_apic_count] = apic_id;
                        local_apic_count += 1;
                    }
                }
            }
            _ => {}
        }
        off += entry_len;
    }

    Ok(MadtSummary {
        local_apic_addr,
        flags,
        local_apic_count,
        local_apic_ids,
        io_apic_count,
        io_apic_addr,
    })
}

/// Parse the first PCIe ECAM allocation entry from an ACPI `MCFG` table.
///
/// # Verification Contract
/// - `requires`: valid SDT bytes with signature `b"MCFG"` and `length >= 44`.
/// - `ensures`: returns `Some(McfgEntry)` when at least one 16-byte entry exists.
/// - `error`: returns `InvalidSignature`, `InvalidLength`, `Truncated`, or `InvalidChecksum`.
pub fn parse_mcfg_bytes(bytes: &[u8]) -> Result<Option<McfgEntry>, AcpiError> {
    let hdr = parse_sdt_header(bytes)?;
    if &hdr.signature != b"MCFG" {
        return Err(AcpiError::InvalidSignature);
    }
    let len = hdr.length as usize;
    let entries_start = SDT_HEADER_LEN + 8; // 8-byte reserved field
    if len < entries_start {
        return Err(AcpiError::InvalidLength);
    }
    if len < entries_start + 16 {
        return Ok(None);
    }
    let base_addr = read_u64_le(bytes, entries_start)?;
    let segment_group = read_u16_le(bytes, entries_start + 8)?;
    let start_bus = bytes[entries_start + 10];
    let end_bus = bytes[entries_start + 11];
    Ok(Some(McfgEntry {
        base_addr,
        segment_group,
        start_bus,
        end_bus,
    }))
}

/// Scan ACPI tables starting at physical `rsdp_addr` (requires identity-mapped access).
///
/// # Safety
/// `rsdp_addr` must point to firmware-provided ACPI tables mapped readable at their
/// physical addresses.
pub unsafe fn scan_from_rsdp(rsdp_addr: u64) -> Result<AcpiSummary, AcpiError> {
    if rsdp_addr == 0 {
        return Err(AcpiError::NullAddress);
    }
    let v1_slice = slice::from_raw_parts(rsdp_addr as *const u8, RSDP_V1_LEN);
    let revision = v1_slice[15];
    let rsdp_bytes = if revision >= 2 {
        let len_bytes = slice::from_raw_parts((rsdp_addr + 20) as *const u8, 4);
        let len =
            u32::from_le_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]) as usize;
        if !(RSDP_V2_MIN_LEN..=4096).contains(&len) {
            return Err(AcpiError::InvalidLength);
        }
        slice::from_raw_parts(rsdp_addr as *const u8, len)
    } else {
        v1_slice
    };
    let rsdp = parse_rsdp_bytes(rsdp_bytes)?;

    let (root_addr, entry_size) = if let Some(xsdt) = rsdp.xsdt_addr {
        if xsdt != 0 {
            (xsdt, 8usize)
        } else {
            (rsdp.rsdt_addr as u64, 4usize)
        }
    } else {
        (rsdp.rsdt_addr as u64, 4usize)
    };
    if root_addr == 0 {
        return Err(AcpiError::UnsupportedRootTable);
    }

    let root_hdr_bytes = slice::from_raw_parts(root_addr as *const u8, SDT_HEADER_LEN);
    let root_len = read_u32_le(root_hdr_bytes, 4)? as usize;
    if !(SDT_HEADER_LEN..=65536).contains(&root_len) {
        return Err(AcpiError::InvalidLength);
    }
    let root_bytes = slice::from_raw_parts(root_addr as *const u8, root_len);
    let root_hdr = parse_sdt_header(root_bytes)?;
    let expected_sig = if entry_size == 8 { b"XSDT" } else { b"RSDT" };
    if &root_hdr.signature != expected_sig {
        return Err(AcpiError::InvalidSignature);
    }

    let payload = &root_bytes[SDT_HEADER_LEN..];
    let table_count = payload.len() / entry_size;
    let mut madt = None;
    let mut mcfg = None;
    let mut has_fadt = false;

    for i in 0..table_count {
        let off = i * entry_size;
        let tbl_addr = if entry_size == 8 {
            read_u64_le(payload, off)?
        } else {
            read_u32_le(payload, off)? as u64
        };
        if tbl_addr == 0 {
            continue;
        }
        let tbl_hdr_bytes = slice::from_raw_parts(tbl_addr as *const u8, SDT_HEADER_LEN);
        let tbl_len = read_u32_le(tbl_hdr_bytes, 4)? as usize;
        if !(SDT_HEADER_LEN..=65536).contains(&tbl_len) {
            continue;
        }
        let tbl_bytes = slice::from_raw_parts(tbl_addr as *const u8, tbl_len);
        let Ok(tbl_hdr) = parse_sdt_header(tbl_bytes) else {
            continue;
        };
        match &tbl_hdr.signature {
            b"APIC" => {
                if let Ok(parsed) = parse_madt_bytes(tbl_bytes) {
                    madt = Some(parsed);
                }
            }
            b"MCFG" => {
                if let Ok(Some(parsed)) = parse_mcfg_bytes(tbl_bytes) {
                    mcfg = Some(parsed);
                }
            }
            b"FACP" => {
                has_fadt = true;
            }
            _ => {}
        }
    }

    Ok(AcpiSummary {
        revision: rsdp.revision,
        table_count,
        madt,
        mcfg,
        has_fadt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fix_checksum(buf: &mut [u8], checksum_off: usize) {
        buf[checksum_off] = 0;
        let sum = buf.iter().fold(0u8, |acc, &b| acc.wrapping_add(b));
        buf[checksum_off] = 0u8.wrapping_sub(sum);
    }

    #[test]
    fn rsdp_v2_valid_and_bad_checksum_rejected() {
        let mut buf = [0u8; 36];
        buf[0..8].copy_from_slice(RSDP_SIGNATURE);
        buf[9..15].copy_from_slice(b"ZEROOS");
        buf[15] = 2; // ACPI 2.0+
        buf[16..20].copy_from_slice(&0x1000_0000u32.to_le_bytes());
        buf[20..24].copy_from_slice(&36u32.to_le_bytes());
        buf[24..32].copy_from_slice(&0x2000_0000u64.to_le_bytes());
        fix_checksum(&mut buf[0..20], 8);
        fix_checksum(&mut buf, 32);

        let rsdp = parse_rsdp_bytes(&buf).unwrap();
        assert_eq!(rsdp.revision, 2);
        assert_eq!(rsdp.oem_id, *b"ZEROOS");
        assert_eq!(rsdp.xsdt_addr, Some(0x2000_0000));

        // Corrupt extended checksum.
        buf[32] ^= 0xFF;
        assert_eq!(parse_rsdp_bytes(&buf), Err(AcpiError::InvalidChecksum));
        // Corrupt signature.
        buf[0] = b'X';
        assert_eq!(parse_rsdp_bytes(&buf), Err(AcpiError::InvalidSignature));
    }

    #[test]
    fn madt_counts_enabled_lapics_and_ioapics() {
        let total = SDT_HEADER_LEN + 8 + 8 + 8 + 12;
        let mut buf = [0u8; SDT_HEADER_LEN + 8 + 8 + 8 + 12];
        buf[0..4].copy_from_slice(b"APIC");
        buf[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        buf[SDT_HEADER_LEN..SDT_HEADER_LEN + 4].copy_from_slice(&0xFEE0_0000u32.to_le_bytes());

        // Entry 0: enabled LAPIC (apic_id=3, flags=1)
        let e0 = SDT_HEADER_LEN + 8;
        buf[e0] = 0;
        buf[e0 + 1] = 8;
        buf[e0 + 3] = 3;
        buf[e0 + 4..e0 + 8].copy_from_slice(&1u32.to_le_bytes());
        // Entry 1: disabled LAPIC (apic_id=5, flags=0)
        let e1 = e0 + 8;
        buf[e1] = 0;
        buf[e1 + 1] = 8;
        buf[e1 + 3] = 5;
        buf[e1 + 4..e1 + 8].copy_from_slice(&0u32.to_le_bytes());
        // Entry 2: I/O APIC (addr=0xFEC0_0000)
        let e2 = e1 + 8;
        buf[e2] = 1;
        buf[e2 + 1] = 12;
        buf[e2 + 4..e2 + 8].copy_from_slice(&0xFEC0_0000u32.to_le_bytes());
        fix_checksum(&mut buf, 9);

        let madt = parse_madt_bytes(&buf).unwrap();
        assert_eq!(madt.local_apic_addr, 0xFEE0_0000);
        assert_eq!(madt.local_apic_count, 1);
        assert_eq!(madt.local_apic_ids[0], 3);
        assert_eq!(madt.io_apic_count, 1);
        assert_eq!(madt.io_apic_addr, 0xFEC0_0000);
    }

    #[test]
    fn madt_preserves_processor_entries_beyond_first_eight() {
        let total = SDT_HEADER_LEN + 8 + 9 * 8;
        let mut buf = [0u8; SDT_HEADER_LEN + 8 + 9 * 8];
        buf[0..4].copy_from_slice(b"APIC");
        buf[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        buf[SDT_HEADER_LEN..SDT_HEADER_LEN + 4].copy_from_slice(&0xFEE0_0000u32.to_le_bytes());
        for id in 0..9u8 {
            let off = SDT_HEADER_LEN + 8 + usize::from(id) * 8;
            buf[off] = 0;
            buf[off + 1] = 8;
            buf[off + 3] = id;
            buf[off + 4..off + 8].copy_from_slice(&1u32.to_le_bytes());
        }
        fix_checksum(&mut buf, 9);

        let madt = parse_madt_bytes(&buf).unwrap();
        assert_eq!(madt.local_apic_count, 9);
        assert_eq!(madt.local_apic_ids[8], 8);
    }

    #[test]
    fn madt_rejects_more_than_256_enabled_xapic_entries() {
        let total = SDT_HEADER_LEN + 8 + 257 * 8;
        let mut buf = [0u8; SDT_HEADER_LEN + 8 + 257 * 8];
        buf[0..4].copy_from_slice(b"APIC");
        buf[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        for idx in 0..257usize {
            let off = SDT_HEADER_LEN + 8 + idx * 8;
            buf[off] = 0;
            buf[off + 1] = 8;
            buf[off + 3] = idx as u8;
            buf[off + 4..off + 8].copy_from_slice(&1u32.to_le_bytes());
        }
        fix_checksum(&mut buf, 9);

        assert_eq!(parse_madt_bytes(&buf), Err(AcpiError::InvalidLength));
    }

    #[test]
    fn madt_applies_valid_address_override_and_rejects_invalid_type5() {
        // Valid 4 KiB-aligned 32-bit override replaces header LAPIC address.
        let total = SDT_HEADER_LEN + 8 + 12;
        let mut buf = [0u8; SDT_HEADER_LEN + 8 + 12];
        buf[0..4].copy_from_slice(b"APIC");
        buf[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        buf[SDT_HEADER_LEN..SDT_HEADER_LEN + 4].copy_from_slice(&0xFEE0_0000u32.to_le_bytes());
        let off = SDT_HEADER_LEN + 8;
        buf[off] = 5;
        buf[off + 1] = 12;
        buf[off + 4..off + 12].copy_from_slice(&0xFEC0_1000u64.to_le_bytes());
        fix_checksum(&mut buf, 9);
        assert_eq!(parse_madt_bytes(&buf).unwrap().local_apic_addr, 0xFEC0_1000);

        // Above 32-bit identity-map range must fail closed.
        buf[off + 4..off + 12].copy_from_slice(&0x0000_0001_FEE0_0000u64.to_le_bytes());
        fix_checksum(&mut buf, 9);
        assert_eq!(
            parse_madt_bytes(&buf),
            Err(AcpiError::UnsupportedLocalApicAddress)
        );

        // Unaligned override must fail closed.
        buf[off + 4..off + 12].copy_from_slice(&0xFEE0_0123u64.to_le_bytes());
        fix_checksum(&mut buf, 9);
        assert_eq!(
            parse_madt_bytes(&buf),
            Err(AcpiError::UnsupportedLocalApicAddress)
        );
    }

    #[test]
    fn madt_handles_x2apic_entries_explicitly() {
        // Type 0 (ID 0) + Type 9 duplicate (ID 0) + Type 9 (ID 5) -> 2 unique CPUs.
        let total = SDT_HEADER_LEN + 8 + 8 + 16 + 16;
        let mut buf = [0u8; SDT_HEADER_LEN + 8 + 8 + 16 + 16];
        buf[0..4].copy_from_slice(b"APIC");
        buf[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        let mut off = SDT_HEADER_LEN + 8;
        buf[off] = 0;
        buf[off + 1] = 8;
        buf[off + 3] = 0;
        buf[off + 4..off + 8].copy_from_slice(&1u32.to_le_bytes());
        off += 8;
        buf[off] = 9;
        buf[off + 1] = 16;
        buf[off + 4..off + 8].copy_from_slice(&0u32.to_le_bytes());
        buf[off + 8..off + 12].copy_from_slice(&1u32.to_le_bytes());
        off += 16;
        buf[off] = 9;
        buf[off + 1] = 16;
        buf[off + 4..off + 8].copy_from_slice(&5u32.to_le_bytes());
        buf[off + 8..off + 12].copy_from_slice(&1u32.to_le_bytes());
        fix_checksum(&mut buf, 9);
        let madt = parse_madt_bytes(&buf).unwrap();
        assert_eq!(madt.local_apic_count, 2);
        assert_eq!(madt.local_apic_ids[..2], [0, 5]);

        // Enabled x2APIC ID > 0xFF must fail closed.
        buf[off + 4..off + 8].copy_from_slice(&0x100u32.to_le_bytes());
        buf[off + 8..off + 12].copy_from_slice(&1u32.to_le_bytes());
        fix_checksum(&mut buf, 9);
        assert_eq!(parse_madt_bytes(&buf), Err(AcpiError::UnsupportedX2Apic));

        // Disabled x2APIC ID > 0xFF is ignored safely.
        buf[off + 8..off + 12].copy_from_slice(&0u32.to_le_bytes());
        fix_checksum(&mut buf, 9);
        assert_eq!(parse_madt_bytes(&buf).unwrap().local_apic_count, 1);
    }

    #[test]
    fn mcfg_parses_ecam_base_and_rejects_bad_length() {
        let total = SDT_HEADER_LEN + 8 + 16;
        let mut buf = [0u8; SDT_HEADER_LEN + 8 + 16];
        buf[0..4].copy_from_slice(b"MCFG");
        buf[4..8].copy_from_slice(&(total as u32).to_le_bytes());
        let e = SDT_HEADER_LEN + 8;
        buf[e..e + 8].copy_from_slice(&0xB000_0000u64.to_le_bytes());
        buf[e + 8..e + 10].copy_from_slice(&0u16.to_le_bytes());
        buf[e + 10] = 0;
        buf[e + 11] = 255;
        fix_checksum(&mut buf, 9);

        let entry = parse_mcfg_bytes(&buf).unwrap().unwrap();
        assert_eq!(entry.base_addr, 0xB000_0000);
        assert_eq!(entry.segment_group, 0);
        assert_eq!(entry.end_bus, 255);

        assert_eq!(parse_sdt_header(&buf[0..10]), Err(AcpiError::Truncated));
    }
}
