use goblin::pe::PE;
use proptest::prelude::*;
use zero_pe::{build_stage8b_fixture, Pe32PlusHeader, STAGE8B_FIXTURE_LEN, STAGE8C_HELLO_PE};

fn assert_zero_pe_matches_goblin(bytes: &[u8]) {
    let zero = Pe32PlusHeader::parse(bytes).expect("ZERO PE parser accepts fixture");
    let goblin = PE::parse(bytes).expect("Goblin PE parser accepts same fixture");

    assert!(goblin.is_64, "Goblin must identify PE32+");
    assert_eq!(zero.machine, goblin.header.coff_header.machine);
    assert_eq!(
        zero.number_of_sections,
        goblin.header.coff_header.number_of_sections
    );
    assert_eq!(zero.number_of_sections as usize, goblin.sections.len());
    assert_eq!(zero.entry_point_rva, goblin.entry);
    assert_eq!(zero.image_base, goblin.image_base);

    let optional = goblin
        .header
        .optional_header
        .expect("PE32+ fixture has an optional header");
    assert_eq!(
        zero.entry_point_rva,
        optional.standard_fields.address_of_entry_point
    );
    assert_eq!(zero.image_base, optional.windows_fields.image_base);
    assert_eq!(
        zero.section_alignment,
        optional.windows_fields.section_alignment
    );
    assert_eq!(zero.file_alignment, optional.windows_fields.file_alignment);
    assert_eq!(zero.size_of_image, optional.windows_fields.size_of_image);
    assert_eq!(
        zero.size_of_headers,
        optional.windows_fields.size_of_headers
    );
    assert_eq!(zero.subsystem, optional.windows_fields.subsystem);

    for (index, other) in goblin.sections.iter().enumerate() {
        let section = zero.section(index).expect("ZERO section exists");
        assert_eq!(section.name, other.name, "section {index} name");
        assert_eq!(
            section.virtual_size, other.virtual_size,
            "section {index} virtual size"
        );
        assert_eq!(
            section.virtual_address, other.virtual_address,
            "section {index} virtual address"
        );
        assert_eq!(
            section.size_of_raw_data, other.size_of_raw_data,
            "section {index} raw size"
        );
        assert_eq!(
            section.pointer_to_raw_data, other.pointer_to_raw_data,
            "section {index} raw offset"
        );
        assert_eq!(
            section.characteristics,
            other.characteristics,
            "section {index} characteristics"
        );
    }
}

#[test]
fn stage8b_synthetic_fixture_matches_goblin() {
    assert_zero_pe_matches_goblin(&build_stage8b_fixture());
}

#[test]
fn stage8c_compiler_fixture_matches_goblin() {
    assert_zero_pe_matches_goblin(STAGE8C_HELLO_PE);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn goblin_differential_survives_section_payload_mutations(
        offset in 0x200usize..STAGE8B_FIXTURE_LEN,
        value in any::<u8>()
    ) {
        // Only section payload bytes change; PE layout metadata remains fixed.
        let mut bytes = build_stage8b_fixture().to_vec();
        bytes[offset] = value;
        assert_zero_pe_matches_goblin(&bytes);
    }
}
