#![no_std]
#![forbid(unsafe_code)]

pub use zero_abi::{
    AbiError, HipcHeader, ABI_PROTOCOL_VERSION, HIPC_HEADER_SIZE, HIPC_MAGIC, HIPC_MAX_HANDLES,
    HIPC_MAX_INLINE_DATA, TLS_IPC_SIZE,
};

pub const HEADER_SIZE: usize = HIPC_HEADER_SIZE;
pub const MAX_HANDLES: usize = HIPC_MAX_HANDLES;
pub const MAX_INLINE_DATA: usize = HIPC_MAX_INLINE_DATA;

/// Fixed 256-byte (`0x100`) per-thread TLS IPC message buffer.
/// No heap allocation and no automatic FFI translation on the hot path.
#[repr(C, align(16))]
#[derive(Clone, Copy)]
pub struct TlsIpcBuffer {
    pub bytes: [u8; TLS_IPC_SIZE],
}

impl Default for TlsIpcBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TlsIpcBuffer {
    pub const fn new() -> Self {
        Self {
            bytes: [0u8; TLS_IPC_SIZE],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HipcMessage<'a> {
    pub cmd_id: u32,
    pub protocol_version: u16,
    pub flags: u8,
    pub data: &'a [u8],
    pub handles: [u32; MAX_HANDLES],
    pub handle_count: usize,
}

/// Encode a raw HIPC message directly into the `0x100`-byte TLS buffer using
/// the canonical `zero_abi::HipcHeader` wire layout.
///
/// Layout:
/// - `[0..4]`   `magic` (`HIPC_MAGIC`)
/// - `[4..8]`   `cmd_id`
/// - `[8..10]`  `protocol_version` (`ABI_PROTOCOL_VERSION`)
/// - `[10..12]` `data_len` (`<= MAX_INLINE_DATA`)
/// - `[12]`     `handle_count` (`<= MAX_HANDLES`)
/// - `[13]`     `flags`
/// - `[14..16]` `reserved` (`0u16`)
/// - `[16..16 + handle_count*4]` raw `u32` handle slots
/// - `[16 + handle_count*4..]`   inline raw payload bytes
///
/// # Verification Contract
/// - `requires`: `data.len() <= MAX_INLINE_DATA` (208) and `handles.len() <= MAX_HANDLES` (8).
/// - `ensures`: writes canonical versioned header, handles, and raw bytes, clears trailing bytes
///   `[total..TLS_IPC_SIZE]` to prevent cross-boundary leaks, and returns `total <= TLS_IPC_SIZE`.
/// - `error`: returns `AbiError::DataTooLarge`, `AbiError::TooManyHandles`, or `AbiError::BufferTooSmall`.
pub fn encode_into(
    buf: &mut TlsIpcBuffer,
    cmd_id: u32,
    flags: u8,
    data: &[u8],
    handles: &[u32],
) -> Result<usize, AbiError> {
    if data.len() > MAX_INLINE_DATA {
        return Err(AbiError::DataTooLarge);
    }
    if handles.len() > MAX_HANDLES {
        return Err(AbiError::TooManyHandles);
    }

    let header = HipcHeader::new(cmd_id, data.len() as u16, handles.len() as u8, flags);
    let total = header.encoded_len()?;

    buf.bytes[0..4].copy_from_slice(&header.magic.to_le_bytes());
    buf.bytes[4..8].copy_from_slice(&header.cmd_id.to_le_bytes());
    buf.bytes[8..10].copy_from_slice(&header.protocol_version.to_le_bytes());
    buf.bytes[10..12].copy_from_slice(&header.data_len.to_le_bytes());
    buf.bytes[12] = header.handle_count;
    buf.bytes[13] = header.flags;
    buf.bytes[14..16].copy_from_slice(&header.reserved.to_le_bytes());

    let mut off = HEADER_SIZE;
    for &h in handles {
        buf.bytes[off..off + 4].copy_from_slice(&h.to_le_bytes());
        off += 4;
    }

    buf.bytes[off..off + data.len()].copy_from_slice(data);
    // Clear trailing bytes so stale data from previous messages cannot leak across trust boundaries.
    buf.bytes[total..TLS_IPC_SIZE].fill(0);
    Ok(total)
}

/// Decode a raw HIPC message from the `0x100`-byte TLS buffer with zero-copy payload slicing.
///
/// Validates the canonical `zero_abi::HipcHeader` fail-closed on magic, `protocol_version`,
/// reserved bytes, handle count, and payload bounds.
///
/// # Verification Contract
/// - `requires`: `buf` encodes a valid `zero_abi::HipcHeader` with matching `ABI_PROTOCOL_VERSION`.
/// - `ensures`: returned `data` slice borrows directly from `buf.bytes` (zero-copy).
/// - `error`: returns `AbiError` on any invalid header field or truncated buffer.
pub fn decode_from(buf: &TlsIpcBuffer) -> Result<HipcMessage<'_>, AbiError> {
    let header = HipcHeader {
        magic: u32::from_le_bytes([buf.bytes[0], buf.bytes[1], buf.bytes[2], buf.bytes[3]]),
        cmd_id: u32::from_le_bytes([buf.bytes[4], buf.bytes[5], buf.bytes[6], buf.bytes[7]]),
        protocol_version: u16::from_le_bytes([buf.bytes[8], buf.bytes[9]]),
        data_len: u16::from_le_bytes([buf.bytes[10], buf.bytes[11]]),
        handle_count: buf.bytes[12],
        flags: buf.bytes[13],
        reserved: u16::from_le_bytes([buf.bytes[14], buf.bytes[15]]),
    };
    header.validate()?;

    let data_len = header.data_len as usize;
    let handle_count = header.handle_count as usize;

    let data_start = HEADER_SIZE + handle_count * 4;
    let data_end = data_start
        .checked_add(data_len)
        .ok_or(AbiError::BufferTooSmall)?;
    if data_end > TLS_IPC_SIZE {
        return Err(AbiError::BufferTooSmall);
    }

    let mut handles = [0u32; MAX_HANDLES];
    let mut off = HEADER_SIZE;
    for slot in handles.iter_mut().take(handle_count) {
        *slot = u32::from_le_bytes([
            buf.bytes[off],
            buf.bytes[off + 1],
            buf.bytes[off + 2],
            buf.bytes[off + 3],
        ]);
        off += 4;
    }

    Ok(HipcMessage {
        cmd_id: header.cmd_id,
        protocol_version: header.protocol_version,
        flags: header.flags,
        data: &buf.bytes[data_start..data_end],
        handles,
        handle_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    #[test]
    fn tls_buffer_size_and_roundtrip_zero_copy() {
        assert_eq!(size_of::<TlsIpcBuffer>(), 0x100);
        let mut buf = TlsIpcBuffer::new();
        let payload = b"zero-hipc";
        let handles = [0x0001_0000u32, 0x0002_0001u32];

        let written = encode_into(&mut buf, 0x1001, 0x05, payload, &handles).unwrap();
        assert_eq!(written, HEADER_SIZE + handles.len() * 4 + payload.len());
        assert_eq!(
            u16::from_le_bytes([buf.bytes[8], buf.bytes[9]]),
            ABI_PROTOCOL_VERSION
        );
        assert_eq!(
            u16::from_le_bytes([buf.bytes[10], buf.bytes[11]]),
            payload.len() as u16
        );
        assert_eq!(buf.bytes[12], handles.len() as u8);
        assert_eq!(buf.bytes[13], 0x05);
        assert_eq!(&buf.bytes[14..16], &[0, 0]);

        let msg = decode_from(&buf).unwrap();
        assert_eq!(msg.cmd_id, 0x1001);
        assert_eq!(msg.protocol_version, ABI_PROTOCOL_VERSION);
        assert_eq!(msg.flags, 0x05);
        assert_eq!(msg.data, payload);
        assert_eq!(msg.handle_count, 2);
        assert_eq!(&msg.handles[..2], &handles);

        // Zero-copy check: decoded slice must point directly into buf.bytes.
        let base = buf.bytes.as_ptr() as usize;
        let ptr = msg.data.as_ptr() as usize;
        assert!(ptr >= base && ptr + msg.data.len() <= base + TLS_IPC_SIZE);
    }

    #[test]
    fn max_bounds_exact_fit() {
        let mut buf = TlsIpcBuffer::new();
        let data = [0xABu8; MAX_INLINE_DATA];
        let handles = [1u32, 2, 3, 4, 5, 6, 7, 8];
        let written = encode_into(&mut buf, 0x42, 0, &data, &handles).unwrap();
        assert_eq!(written, TLS_IPC_SIZE);

        let msg = decode_from(&buf).unwrap();
        assert_eq!(msg.data.len(), MAX_INLINE_DATA);
        assert_eq!(msg.handle_count, MAX_HANDLES);
        assert_eq!(msg.handles, handles);
    }

    #[test]
    fn rejects_oversized_data_handles_and_corrupt_header() {
        let mut buf = TlsIpcBuffer::new();
        let too_big = [0u8; MAX_INLINE_DATA + 1];
        assert_eq!(
            encode_into(&mut buf, 1, 0, &too_big, &[]),
            Err(AbiError::DataTooLarge)
        );
        let too_many = [0u32; MAX_HANDLES + 1];
        assert_eq!(
            encode_into(&mut buf, 1, 0, b"ok", &too_many),
            Err(AbiError::TooManyHandles)
        );
        assert_eq!(decode_from(&buf), Err(AbiError::InvalidMagic));

        // Corrupt protocol_version to 0 and to CURRENT + 1 -> VersionMismatch.
        encode_into(&mut buf, 1, 0, b"hi", &[]).unwrap();
        buf.bytes[8..10].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(decode_from(&buf), Err(AbiError::VersionMismatch));
        buf.bytes[8..10].copy_from_slice(&(ABI_PROTOCOL_VERSION + 1).to_le_bytes());
        assert_eq!(decode_from(&buf), Err(AbiError::VersionMismatch));

        // Corrupt data_len at [10..12] after a valid encode.
        encode_into(&mut buf, 1, 0, b"hi", &[]).unwrap();
        buf.bytes[10..12].copy_from_slice(&((MAX_INLINE_DATA + 1) as u16).to_le_bytes());
        assert_eq!(decode_from(&buf), Err(AbiError::DataTooLarge));

        // Tail zeroing clears stale bytes from prior longer messages, and non-zero reserved fails.
        buf.bytes.fill(0xEE);
        let written = encode_into(&mut buf, 2, 0, b"ok", &[]).unwrap();
        assert!(buf.bytes[written..TLS_IPC_SIZE].iter().all(|&b| b == 0));
        buf.bytes[14] = 1;
        assert_eq!(decode_from(&buf), Err(AbiError::ReservedNonZero));
        buf.bytes[14] = 0;
        buf.bytes[15] = 0x80;
        assert_eq!(decode_from(&buf), Err(AbiError::ReservedNonZero));
    }
}
