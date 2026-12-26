use cap::{CapError, CapTable, KernelObjectId, ObjectKind};
use hipc::{encode_into, TlsIpcBuffer};
use zero_filer::{
    decode_list_reply, decode_read_reply, decode_stat_reply, encode_list, encode_read, encode_stat,
    handle_request, FilerCmd, FilerDirEntry, FilerError, FilerPathError, FilerStore, Rights,
    ABI_PROTOCOL_VERSION, FILER_MAX_LIST_ENTRIES, FILER_MAX_PATH_BYTES, FILER_PATH_HEADER_SIZE,
    FILER_WRITE_RESERVED_CMD_ID, FILER_WRITE_RIGHTS,
};

const FILER_CAP_OBJECT_ID: u64 = 0x7D04;
const FIXTURE_FILE: &[u8] = b"ZERO OS read-only fixture\n";

fn sentinel_response() -> TlsIpcBuffer {
    let mut response = TlsIpcBuffer::new();
    response.bytes.fill(0xA5);
    response
}

pub fn run_filer_self_test() {
    let store = FilerStore::new();

    // Rights originate only from the kernel CapTable, never from an IPC payload field.
    let mut caps: CapTable<1> = CapTable::new();
    let ro_handle = caps
        .insert(
            KernelObjectId(FILER_CAP_OBJECT_ID),
            ObjectKind::Service,
            Rights::READ,
        )
        .expect("FILER READ-only capability insert failed");
    let (object_id, object_kind, caller_rights) = caps
        .resolve(ro_handle, Rights::READ)
        .expect("FILER READ-only capability resolve failed");
    assert_eq!(object_id, KernelObjectId(FILER_CAP_OBJECT_ID));
    assert_eq!(object_kind, ObjectKind::Service);
    assert_eq!(caller_rights, Rights::READ);

    let cap_ro_reject = matches!(
        caps.resolve(ro_handle, FILER_WRITE_RIGHTS),
        Err(CapError::AccessDenied)
    );
    assert!(cap_ro_reject, "FILER CapTable amplified READ into WRITE");

    let mut request = TlsIpcBuffer::new();
    let mut response = TlsIpcBuffer::new();

    // Positive List: only the two immediate children of the fixture root are returned.
    encode_list(&mut request, b"/", caller_rights).expect("FILER List encode failed");
    handle_request(&request, &mut response, caller_rights, &store)
        .expect("FILER List handler failed");
    let mut entries = [FilerDirEntry::empty(); FILER_MAX_LIST_ENTRIES];
    let entry_count = decode_list_reply(&response, &mut entries).expect("FILER List decode failed");
    assert_eq!(
        entry_count, 2,
        "FILER List returned an unexpected entry count"
    );
    assert_eq!(entries[0].name(), b"README.TXT");
    assert_eq!(entries[1].name(), b"DOCS");
    assert!(!entries[0].is_dir());
    assert!(entries[1].is_dir());
    assert!(entries
        .iter()
        .take(entry_count)
        .all(FilerDirEntry::readonly));

    // Positive Stat: the immutable fixture metadata is present and read-only.
    encode_stat(&mut request, b"README.TXT", caller_rights).expect("FILER Stat encode failed");
    handle_request(&request, &mut response, caller_rights, &store)
        .expect("FILER Stat handler failed");
    let stat = decode_stat_reply(&response).expect("FILER Stat decode failed");
    assert_eq!(stat.size(), FIXTURE_FILE.len() as u64);
    assert!(!stat.is_dir());
    assert!(stat.readonly());

    // Positive Read: return the complete known fixture, not an empty success fallback.
    encode_read(
        &mut request,
        b"README.TXT",
        0,
        FIXTURE_FILE.len() as u16,
        caller_rights,
    )
    .expect("FILER Read encode failed");
    handle_request(&request, &mut response, caller_rights, &store)
        .expect("FILER Read handler failed");
    let mut file_bytes = [0u8; 64];
    let read_len = decode_read_reply(&response, &mut file_bytes).expect("FILER Read decode failed");
    assert_eq!(&file_bytes[..read_len], FIXTURE_FILE);

    // Negative traversal test bypasses the client encoder and exercises kernel-side validation.
    let traversal_path = b"../README.TXT";
    let mut path_payload = [0u8; FILER_PATH_HEADER_SIZE + FILER_MAX_PATH_BYTES];
    path_payload[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
    path_payload[2..4].copy_from_slice(&(traversal_path.len() as u16).to_le_bytes());
    let path_end = FILER_PATH_HEADER_SIZE + traversal_path.len();
    path_payload[FILER_PATH_HEADER_SIZE..path_end].copy_from_slice(traversal_path);

    let mut response = sentinel_response();
    let response_before = response.bytes;
    encode_into(
        &mut request,
        FilerCmd::Stat as u32,
        0,
        &path_payload[..path_end],
        &[],
    )
    .expect("FILER traversal request encode failed");
    let traversal_reject = matches!(
        handle_request(&request, &mut response, caller_rights, &store),
        Err(FilerError::InvalidPath(FilerPathError::Traversal))
    );
    assert!(traversal_reject, "FILER accepted a traversal path");
    assert_eq!(
        response.bytes, response_before,
        "FILER traversal rejection wrote a partial or empty response"
    );

    // Negative write test: the only handle contains READ, and the handler receives that resolved
    // value. An IPC request cannot supply or override caller_rights.
    let mut response = sentinel_response();
    let response_before = response.bytes;
    encode_into(
        &mut request,
        FILER_WRITE_RESERVED_CMD_ID,
        0,
        b"forbidden",
        &[],
    )
    .expect("FILER reserved-write request encode failed");
    let ro_reject = matches!(
        handle_request(&request, &mut response, caller_rights, &store),
        Err(FilerError::AccessDenied)
    );
    assert!(
        ro_reject,
        "FILER accepted a write request with a READ-only capability"
    );
    assert_eq!(
        response.bytes, response_before,
        "FILER write rejection wrote a partial or empty response"
    );

    // The fixture remains byte-for-byte unchanged after the denied write request.
    encode_read(
        &mut request,
        b"README.TXT",
        0,
        FIXTURE_FILE.len() as u16,
        caller_rights,
    )
    .expect("FILER post-rejection Read encode failed");
    handle_request(&request, &mut response, caller_rights, &store)
        .expect("FILER post-rejection Read handler failed");
    let mut after_reject = [0u8; 64];
    let after_reject_len = decode_read_reply(&response, &mut after_reject)
        .expect("FILER post-rejection decode failed");
    assert_eq!(&after_reject[..after_reject_len], FIXTURE_FILE);

    // Negative out-of-bounds test. Rejections must not produce a zero-length success response.
    let mut response = sentinel_response();
    let response_before = response.bytes;
    encode_read(
        &mut request,
        b"README.TXT",
        (FIXTURE_FILE.len() - 1) as u64,
        2,
        caller_rights,
    )
    .expect("FILER out-of-bounds request encode failed");
    let oob_reject = matches!(
        handle_request(&request, &mut response, caller_rights, &store),
        Err(FilerError::OutOfBounds)
    );
    assert!(oob_reject, "FILER accepted an out-of-bounds read");
    assert_eq!(
        response.bytes, response_before,
        "FILER out-of-bounds rejection wrote a partial or empty response"
    );

    // Negative not-found test: not-found is explicit, never mapped to an empty reply.
    let mut response = sentinel_response();
    let response_before = response.bytes;
    encode_stat(&mut request, b"MISSING.TXT", caller_rights)
        .expect("FILER not-found request encode failed");
    let not_found_reject = matches!(
        handle_request(&request, &mut response, caller_rights, &store),
        Err(FilerError::NotFound)
    );
    assert!(
        not_found_reject,
        "FILER returned success for a missing path"
    );
    assert_eq!(
        response.bytes, response_before,
        "FILER not-found rejection wrote a partial or empty response"
    );
}
