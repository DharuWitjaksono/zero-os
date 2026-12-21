#![no_std]

pub const TLS_IPC_SIZE: usize = 0x100;
pub const HEADER_SIZE: usize = 16;
pub const MAX_HANDLES: usize = 8;
pub const MAX_INLINE_DATA: usize = TLS_IPC_SIZE - HEADER_SIZE - (MAX_HANDLES * 4);
pub const HIPC_MAGIC: u32 = 0x4350_4948; // "HIPC" little-endian

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HipcError {
    DataTooLarge,
    TooManyHandles,
    InvalidMagic,
    InvalidReserved,
    TruncatedBuffer,
}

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
    pub flags: u8,
    pub data: &'a [u8],
    pub handles: [u32; MAX_HANDLES],
    pub handle_count: usize,
}

/// Encode a raw HIPC message directly into the `0x100`-byte TLS buffer.
///
/// Layout:
/// - `[0..4]`   magic (`HIPC_MAGIC`)
/// - `[4..8]`   cmd_id
/// - `[8..10]`  data_len (`<= MAX_INLINE_DATA`)
/// - `[10]`     handle_count (`<= MAX_HANDLES`)
/// - `[11]`     flags
/// - `[12..16]` reserved (0)
/// - `[16..16 + handle_count*4]` raw `u32` handle slots
/// - `[16 + handle_count*4..]`   inline raw payload bytes
///
/// # Verification Contract
/// - `requires`: `data.len() <= MAX_INLINE_DATA` (208) and `handles.len() <= MAX_HANDLES` (8).
/// - `ensures`: writes header, handles, and raw bytes with zero translation and returns
///   total encoded bytes `<= TLS_IPC_SIZE` (256).
/// - `error`: returns `DataTooLarge` or `TooManyHandles`.
pub fn encode_into(
    buf: &mut TlsIpcBuffer,
    cmd_id: u32,
    flags: u8,
    data: &[u8],
    handles: &[u32],
) -> Result<usize, HipcError> {
    if data.len() > MAX_INLINE_DATA {
        return Err(HipcError::DataTooLarge);
    }
    if handles.len() > MAX_HANDLES {
        return Err(HipcError::TooManyHandles);
    }

    let handle_bytes = handles.len() * 4;
    let total = HEADER_SIZE + handle_bytes + data.len();
    if total > TLS_IPC_SIZE {
        return Err(HipcError::DataTooLarge);
    }

    buf.bytes[0..4].copy_from_slice(&HIPC_MAGIC.to_le_bytes());
    buf.bytes[4..8].copy_from_slice(&cmd_id.to_le_bytes());
    buf.bytes[8..10].copy_from_slice(&(data.len() as u16).to_le_bytes());
    buf.bytes[10] = handles.len() as u8;
    buf.bytes[11] = flags;
    buf.bytes[12..16].copy_from_slice(&0u32.to_le_bytes());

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
/// # Verification Contract
/// - `requires`: `buf` starts with `HIPC_MAGIC` and encodes valid bounded lengths.
/// - `ensures`: returned `data` slice borrows directly from `buf.bytes` (zero-copy).
/// - `error`: returns `InvalidMagic`, `DataTooLarge`, `TooManyHandles`, or `TruncatedBuffer`.
pub fn decode_from(buf: &TlsIpcBuffer) -> Result<HipcMessage<'_>, HipcError> {
    let magic = u32::from_le_bytes([buf.bytes[0], buf.bytes[1], buf.bytes[2], buf.bytes[3]]);
    if magic != HIPC_MAGIC {
        return Err(HipcError::InvalidMagic);
    }
    let cmd_id = u32::from_le_bytes([buf.bytes[4], buf.bytes[5], buf.bytes[6], buf.bytes[7]]);
    let data_len = u16::from_le_bytes([buf.bytes[8], buf.bytes[9]]) as usize;
    let handle_count = buf.bytes[10] as usize;
    let flags = buf.bytes[11];
    if buf.bytes[12..16] != [0, 0, 0, 0] {
        return Err(HipcError::InvalidReserved);
    }

    if handle_count > MAX_HANDLES {
        return Err(HipcError::TooManyHandles);
    }
    if data_len > MAX_INLINE_DATA {
        return Err(HipcError::DataTooLarge);
    }

    let data_start = HEADER_SIZE + handle_count * 4;
    let data_end = data_start
        .checked_add(data_len)
        .ok_or(HipcError::TruncatedBuffer)?;
    if data_end > TLS_IPC_SIZE {
        return Err(HipcError::TruncatedBuffer);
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
        cmd_id,
        flags,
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

        let msg = decode_from(&buf).unwrap();
        assert_eq!(msg.cmd_id, 0x1001);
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
    fn rejects_oversized_data_handles_and_corrupt_magic() {
        let mut buf = TlsIpcBuffer::new();
        let too_big = [0u8; MAX_INLINE_DATA + 1];
        assert_eq!(
            encode_into(&mut buf, 1, 0, &too_big, &[]),
            Err(HipcError::DataTooLarge)
        );
        let too_many = [0u32; MAX_HANDLES + 1];
        assert_eq!(
            encode_into(&mut buf, 1, 0, b"ok", &too_many),
            Err(HipcError::TooManyHandles)
        );
        assert_eq!(decode_from(&buf), Err(HipcError::InvalidMagic));

        // Corrupt data_len after a valid encode.
        encode_into(&mut buf, 1, 0, b"hi", &[]).unwrap();
        buf.bytes[8..10].copy_from_slice(&((MAX_INLINE_DATA + 1) as u16).to_le_bytes());
        assert_eq!(decode_from(&buf), Err(HipcError::DataTooLarge));

        // Tail zeroing clears stale bytes from prior longer messages, and non-zero reserved fails.
        buf.bytes.fill(0xEE);
        let written = encode_into(&mut buf, 2, 0, b"ok", &[]).unwrap();
        assert!(buf.bytes[written..TLS_IPC_SIZE].iter().all(|&b| b == 0));
        buf.bytes[12] = 1;
        assert_eq!(decode_from(&buf), Err(HipcError::InvalidReserved));
    }
}
