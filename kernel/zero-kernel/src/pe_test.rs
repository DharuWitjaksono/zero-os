use zero_pe::{
    Pe32PlusHeader, PeError, SectionHeader, IMAGE_FILE_MACHINE_AMD64, IMAGE_SCN_MEM_EXECUTE,
    IMAGE_SUBSYSTEM_WINDOWS_CUI, MAX_SECTIONS, PE32_PLUS_MAGIC,
};

const LFANEW: usize = 0x40;
const COFF_OFFSET: usize = LFANEW + 4;
const OPTIONAL_OFFSET: usize = COFF_OFFSET + 20;
const OPTIONAL_SIZE: usize = 112 + 16 * 8;
const SECTION_TABLE_OFFSET: usize = OPTIONAL_OFFSET + OPTIONAL_SIZE;
const SECTION_TABLE_END: usize = SECTION_TABLE_OFFSET + 40;
const PE_LEN: usize = 0x1A0;

const fn with_u16(mut bytes: [u8; PE_LEN], offset: usize, value: u16) -> [u8; PE_LEN] {
    let encoded = value.to_le_bytes();
    bytes[offset] = encoded[0];
    bytes[offset + 1] = encoded[1];
    bytes
}

const fn with_u32(mut bytes: [u8; PE_LEN], offset: usize, value: u32) -> [u8; PE_LEN] {
    let encoded = value.to_le_bytes();
    bytes[offset] = encoded[0];
    bytes[offset + 1] = encoded[1];
    bytes[offset + 2] = encoded[2];
    bytes[offset + 3] = encoded[3];
    bytes
}

const fn with_u64(mut bytes: [u8; PE_LEN], offset: usize, value: u64) -> [u8; PE_LEN] {
    let encoded = value.to_le_bytes();
    let mut index = 0;
    while index < encoded.len() {
        bytes[offset + index] = encoded[index];
        index += 1;
    }
    bytes
}

const fn with_byte(mut bytes: [u8; PE_LEN], offset: usize, value: u8) -> [u8; PE_LEN] {
    bytes[offset] = value;
    bytes
}

const fn build_valid_pe() -> [u8; PE_LEN] {
    let mut bytes = [0u8; PE_LEN];

    bytes[0] = b'M';
    bytes[1] = b'Z';
    bytes[LFANEW] = b'P';
    bytes[LFANEW + 1] = b'E';
    bytes = with_u32(bytes, 0x3C, LFANEW as u32);

    bytes = with_u16(bytes, COFF_OFFSET, IMAGE_FILE_MACHINE_AMD64);
    bytes = with_u16(bytes, COFF_OFFSET + 2, 1);
    bytes = with_u16(bytes, COFF_OFFSET + 16, OPTIONAL_SIZE as u16);
    bytes = with_u16(bytes, COFF_OFFSET + 18, 0x0022);

    bytes = with_u16(bytes, OPTIONAL_OFFSET, PE32_PLUS_MAGIC);
    bytes = with_u32(bytes, OPTIONAL_OFFSET + 16, 0x1000);
    bytes = with_u64(bytes, OPTIONAL_OFFSET + 24, 0x0001_4000_0000);
    bytes = with_u32(bytes, OPTIONAL_OFFSET + 32, 0x1000);
    bytes = with_u32(bytes, OPTIONAL_OFFSET + 36, 0x200);
    bytes = with_u32(bytes, OPTIONAL_OFFSET + 56, 0x2000);
    bytes = with_u32(bytes, OPTIONAL_OFFSET + 60, 0x200);
    bytes = with_u16(bytes, OPTIONAL_OFFSET + 68, IMAGE_SUBSYSTEM_WINDOWS_CUI);
    bytes = with_u32(bytes, OPTIONAL_OFFSET + 108, 16);

    bytes[SECTION_TABLE_OFFSET] = b'.';
    bytes[SECTION_TABLE_OFFSET + 1] = b't';
    bytes[SECTION_TABLE_OFFSET + 2] = b'e';
    bytes[SECTION_TABLE_OFFSET + 3] = b'x';
    bytes[SECTION_TABLE_OFFSET + 4] = b't';
    bytes = with_u32(bytes, SECTION_TABLE_OFFSET + 8, 0x200);
    bytes = with_u32(bytes, SECTION_TABLE_OFFSET + 12, 0x1000);
    bytes = with_u32(bytes, SECTION_TABLE_OFFSET + 16, 0x20);
    bytes = with_u32(bytes, SECTION_TABLE_OFFSET + 20, 0x180);
    bytes = with_u32(
        bytes,
        SECTION_TABLE_OFFSET + 36,
        IMAGE_SCN_MEM_EXECUTE | 0x4000_0020,
    );

    bytes
}

static VALID_PE: [u8; PE_LEN] = build_valid_pe();
static BAD_DOS_MAGIC: [u8; PE_LEN] = with_u16(build_valid_pe(), 0, 0xDEAD);
static BAD_MACHINE: [u8; PE_LEN] = with_u16(build_valid_pe(), COFF_OFFSET, 0x014C);
static BAD_SIGNATURE: [u8; PE_LEN] = with_byte(build_valid_pe(), LFANEW, b'X');
static BAD_ENTRY_POINT: [u8; PE_LEN] = with_u32(build_valid_pe(), OPTIONAL_OFFSET + 16, 0x3000);
static TOO_MANY_SECTIONS: [u8; PE_LEN] =
    with_u16(build_valid_pe(), COFF_OFFSET + 2, (MAX_SECTIONS + 1) as u16);

pub fn run_pe_self_test() {
    let header = Pe32PlusHeader::parse(&VALID_PE).expect("valid PE32+ fixture must parse");
    assert_eq!(header.machine, IMAGE_FILE_MACHINE_AMD64);
    assert_eq!(header.number_of_sections, 1);
    assert_eq!(header.entry_point_rva, 0x1000);
    assert_eq!(header.subsystem, IMAGE_SUBSYSTEM_WINDOWS_CUI);

    let section = header.section(0).expect("fixture section 0 must exist");
    assert_eq!(
        section,
        SectionHeader {
            name: *b".text\0\0\0",
            virtual_size: 0x200,
            virtual_address: 0x1000,
            size_of_raw_data: 0x20,
            pointer_to_raw_data: 0x180,
            characteristics: IMAGE_SCN_MEM_EXECUTE | 0x4000_0020,
        }
    );
    assert!(section.is_executable());
    assert_eq!(header.section(1), None);

    assert!(matches!(
        Pe32PlusHeader::parse(&BAD_DOS_MAGIC),
        Err(PeError::InvalidDosMagic)
    ));
    assert!(matches!(
        Pe32PlusHeader::parse(&BAD_MACHINE),
        Err(PeError::UnsupportedMachine(_))
    ));
    assert!(matches!(
        Pe32PlusHeader::parse(&BAD_SIGNATURE),
        Err(PeError::InvalidPeSignature)
    ));
    assert!(matches!(
        Pe32PlusHeader::parse(&VALID_PE[..SECTION_TABLE_END - 1]),
        Err(PeError::SectionTableOutOfBounds)
    ));
    assert!(matches!(
        Pe32PlusHeader::parse(&BAD_ENTRY_POINT),
        Err(PeError::EntryPointNotInExecutableSection)
    ));
    assert!(matches!(
        Pe32PlusHeader::parse(&TOO_MANY_SECTIONS),
        Err(PeError::TooManySections)
    ));
}
