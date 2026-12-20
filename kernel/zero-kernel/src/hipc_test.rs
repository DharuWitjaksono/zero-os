use hipc::{
    decode_from, encode_into, HipcError, TlsIpcBuffer, MAX_HANDLES, MAX_INLINE_DATA, TLS_IPC_SIZE,
};

pub fn run_hipc_self_test() -> (usize, bool) {
    let mut buf = TlsIpcBuffer::new();
    let payload = b"zero-hipc";
    let handles = [0x0001_0000u32, 0x0002_0001u32];

    let written = encode_into(&mut buf, 0x1001, 0, payload, &handles).expect("HIPC encode failed");
    let msg = decode_from(&buf).expect("HIPC decode failed");
    assert_eq!(msg.cmd_id, 0x1001);
    assert_eq!(msg.data, payload);
    assert_eq!(msg.handle_count, 2);
    assert_eq!(&msg.handles[..2], &handles);

    let base = buf.bytes.as_ptr() as usize;
    let ptr = msg.data.as_ptr() as usize;
    let zero_copy = ptr >= base && ptr + msg.data.len() <= base + TLS_IPC_SIZE;
    assert!(zero_copy);

    let too_big = [0u8; MAX_INLINE_DATA + 1];
    assert_eq!(
        encode_into(&mut buf, 1, 0, &too_big, &[]),
        Err(HipcError::DataTooLarge)
    );
    let too_many = [0u32; MAX_HANDLES + 1];
    assert_eq!(
        encode_into(&mut buf, 1, 0, b"x", &too_many),
        Err(HipcError::TooManyHandles)
    );

    (written, zero_copy)
}
