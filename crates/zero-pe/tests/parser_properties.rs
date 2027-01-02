use proptest::prelude::*;
use zero_pe::{
    apply_base_relocations, build_stage8b_fixture, parse_stage8c_directories,
    validate_base_relocations, validate_stage8b_layout, DataDirectory, MappingPlan,
    Pe32PlusHeader, STAGE8B_FIXTURE_LEN, STAGE8C_HELLO_PE,
};

fn exercise_parser_surface(bytes: &[u8]) {
    let _ = Pe32PlusHeader::parse(bytes);
    let _ = validate_stage8b_layout(bytes);
    let _ = MappingPlan::build(bytes);
    let _ = parse_stage8c_directories(bytes);

    let mut relocated_image = bytes.to_vec();
    let _ = validate_base_relocations(bytes, bytes, u64::MAX, 0);
    let _ = apply_base_relocations(&mut relocated_image, bytes, u64::MAX, 0);

    // Exercise import validation on an intentionally hostile directory range.
    let import_dir = DataDirectory {
        virtual_address: u32::MAX,
        size: u32::MAX,
    };
    let _ = zero_pe::validate_imports(bytes, import_dir, &[]);
    let mut import_image = bytes.to_vec();
    let _ = zero_pe::resolve_imports(&mut import_image, import_dir, &[]);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn arbitrary_byte_slices_do_not_panic(
        bytes in prop::collection::vec(any::<u8>(), 0..4096)
    ) {
        exercise_parser_surface(&bytes);
    }

    #[test]
    fn single_byte_mutations_of_valid_fixture_do_not_panic(
        offset in 0usize..STAGE8B_FIXTURE_LEN,
        value in any::<u8>()
    ) {
        let mut bytes = build_stage8b_fixture().to_vec();
        bytes[offset] = value;
        exercise_parser_surface(&bytes);

        let mut compiler_fixture = STAGE8C_HELLO_PE.to_vec();
        let compiler_offset = offset % compiler_fixture.len();
        compiler_fixture[compiler_offset] = value;
        exercise_parser_surface(&compiler_fixture);
    }
}
