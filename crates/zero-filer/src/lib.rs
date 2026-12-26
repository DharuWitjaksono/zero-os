//! zero-filer — bounded, strictly read-only file service model (Stage 7d, app #4).
//!
//! This PR uses a fixed in-memory fixture only. No FAT parsing, AHCI access,
//! DMA, raw port I/O, heap allocation, or write operation is implemented.
//! Runtime capability resolution remains the kernel's responsibility.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use hipc::{decode_from, encode_into, TlsIpcBuffer};
use zero_abi::validate_path_bytes;
pub use zero_abi::{
    AbiError, FilerCmd, FilerDirEntry, FilerListHeader, FilerPathError, FilerStatReply, Rights,
    ABI_PROTOCOL_VERSION, FILER_DIRENT_SIZE, FILER_LIST_HEADER_SIZE, FILER_LIST_REPLY_MAX_SIZE,
    FILER_MAX_LIST_ENTRIES, FILER_MAX_NAME_BYTES, FILER_MAX_PATH_BYTES, FILER_MAX_READ_BYTES,
    FILER_PATH_HEADER_SIZE, FILER_READ_HEADER_SIZE, FILER_READ_REPLY_MAX_SIZE, FILER_STAT_SIZE,
    FILER_WRITE_RESERVED_CMD_ID,
};

pub const FILER_READ_RIGHTS: Rights = Rights::READ;
pub const FILER_WRITE_RIGHTS: Rights = Rights::READ.union(Rights::WRITE);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilerError {
    Abi(AbiError),
    AccessDenied,
    UnexpectedCommand(u32),
    UnsupportedWrite,
    InvalidPath(FilerPathError),
    NotFound,
    NotDirectory,
    IsDirectory,
    BufferTooSmall,
    TooManyEntries,
    OffsetOverflow,
    OutOfBounds,
    InvalidLength,
    UnexpectedHandles(usize),
    UnexpectedFlags(u8),
    PayloadLengthMismatch { expected: usize, got: usize },
}

impl From<AbiError> for FilerError {
    fn from(error: AbiError) -> Self {
        Self::Abi(error)
    }
}

#[derive(Clone, Copy)]
struct FixtureNode {
    path: &'static str,
    data: &'static [u8],
    is_dir: bool,
}

static FIXTURE_NODES: [FixtureNode; 4] = [
    FixtureNode {
        path: "/",
        data: b"",
        is_dir: true,
    },
    FixtureNode {
        path: "README.TXT",
        data: b"ZERO OS read-only fixture\n",
        is_dir: false,
    },
    FixtureNode {
        path: "DOCS",
        data: b"",
        is_dir: true,
    },
    FixtureNode {
        path: "DOCS/INTRO.TXT",
        data: b"zero-filer fixture backend; no storage I/O\n",
        is_dir: false,
    },
];

/// Immutable fixture store used only to validate the Stage 7d service contract.
pub struct FilerStore {
    nodes: &'static [FixtureNode],
}

impl Default for FilerStore {
    fn default() -> Self {
        Self::new()
    }
}

impl FilerStore {
    pub const fn new() -> Self {
        Self {
            nodes: &FIXTURE_NODES,
        }
    }

    fn lookup(&self, path: &[u8]) -> Result<&FixtureNode, FilerError> {
        validate_path_bytes(path).map_err(FilerError::InvalidPath)?;
        self.nodes
            .iter()
            .find(|node| node.path.as_bytes() == path)
            .ok_or(FilerError::NotFound)
    }

    fn list(&self, path: &[u8], out: &mut [FilerDirEntry]) -> Result<usize, FilerError> {
        let directory = self.lookup(path)?;
        if !directory.is_dir {
            return Err(FilerError::NotDirectory);
        }
        if out.len() > FILER_MAX_LIST_ENTRIES {
            return Err(FilerError::TooManyEntries);
        }

        let mut needed = 0usize;
        for node in self.nodes {
            if immediate_child_name(path, node.path.as_bytes()).is_some() {
                needed += 1;
            }
        }
        if needed > out.len() {
            return Err(FilerError::BufferTooSmall);
        }

        let mut written = 0usize;
        for node in self.nodes {
            if let Some(name) = immediate_child_name(path, node.path.as_bytes()) {
                let size = if node.is_dir {
                    0
                } else {
                    node.data.len() as u64
                };
                out[written] = FilerDirEntry::new(name, size, node.is_dir)?;
                written += 1;
            }
        }
        Ok(written)
    }

    fn stat(&self, path: &[u8]) -> Result<FilerStatReply, FilerError> {
        let node = self.lookup(path)?;
        let size = if node.is_dir {
            0
        } else {
            node.data.len() as u64
        };
        Ok(FilerStatReply::new(size, node.is_dir))
    }

    fn read(&self, path: &[u8], offset: u64, out: &mut [u8]) -> Result<usize, FilerError> {
        if out.is_empty() || out.len() > FILER_MAX_READ_BYTES {
            return Err(FilerError::InvalidLength);
        }
        let node = self.lookup(path)?;
        if node.is_dir {
            return Err(FilerError::IsDirectory);
        }

        let len = out.len() as u64;
        let end = offset.checked_add(len).ok_or(FilerError::OffsetOverflow)?;
        let file_size = node.data.len() as u64;
        if end > file_size {
            return Err(FilerError::OutOfBounds);
        }

        let start = usize::try_from(offset).map_err(|_| FilerError::OutOfBounds)?;
        let end = usize::try_from(end).map_err(|_| FilerError::OutOfBounds)?;
        out.copy_from_slice(&node.data[start..end]);
        Ok(out.len())
    }
}

fn immediate_child_name<'a>(parent: &[u8], candidate: &'a [u8]) -> Option<&'a [u8]> {
    if parent == b"/" {
        if candidate == b"/" || candidate.contains(&b'/') {
            return None;
        }
        return Some(candidate);
    }

    if candidate.len() <= parent.len()
        || &candidate[..parent.len()] != parent
        || candidate[parent.len()] != b'/'
    {
        return None;
    }
    let name = &candidate[parent.len() + 1..];
    if name.is_empty() || name.contains(&b'/') {
        None
    } else {
        Some(name)
    }
}

fn check_read_rights(rights: Rights) -> Result<(), FilerError> {
    if rights.contains(FILER_READ_RIGHTS) {
        Ok(())
    } else {
        Err(FilerError::AccessDenied)
    }
}

fn encode_path_request(
    buf: &mut TlsIpcBuffer,
    cmd: FilerCmd,
    path: &[u8],
    caller_rights: Rights,
) -> Result<usize, FilerError> {
    check_read_rights(caller_rights)?;
    validate_path_bytes(path).map_err(FilerError::InvalidPath)?;

    let payload_len = FILER_PATH_HEADER_SIZE
        .checked_add(path.len())
        .ok_or(FilerError::InvalidLength)?;
    let mut payload = [0u8; FILER_PATH_HEADER_SIZE + FILER_MAX_PATH_BYTES];
    payload[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
    payload[2..4].copy_from_slice(&(path.len() as u16).to_le_bytes());
    payload[4..payload_len].copy_from_slice(path);
    Ok(encode_into(
        buf,
        cmd as u32,
        0,
        &payload[..payload_len],
        &[],
    )?)
}

pub fn encode_list(
    buf: &mut TlsIpcBuffer,
    path: &[u8],
    caller_rights: Rights,
) -> Result<usize, FilerError> {
    encode_path_request(buf, FilerCmd::List, path, caller_rights)
}

pub fn encode_stat(
    buf: &mut TlsIpcBuffer,
    path: &[u8],
    caller_rights: Rights,
) -> Result<usize, FilerError> {
    encode_path_request(buf, FilerCmd::Stat, path, caller_rights)
}

pub fn encode_read(
    buf: &mut TlsIpcBuffer,
    path: &[u8],
    offset: u64,
    len: u16,
    caller_rights: Rights,
) -> Result<usize, FilerError> {
    check_read_rights(caller_rights)?;
    validate_path_bytes(path).map_err(FilerError::InvalidPath)?;
    if len == 0 || len as usize > FILER_MAX_READ_BYTES {
        return Err(FilerError::InvalidLength);
    }

    let payload_len = FILER_READ_HEADER_SIZE
        .checked_add(path.len())
        .ok_or(FilerError::InvalidLength)?;
    let mut payload = [0u8; FILER_READ_HEADER_SIZE + FILER_MAX_PATH_BYTES];
    payload[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
    payload[2..4].copy_from_slice(&(path.len() as u16).to_le_bytes());
    payload[4..12].copy_from_slice(&offset.to_le_bytes());
    payload[12..14].copy_from_slice(&len.to_le_bytes());
    payload[14..16].copy_from_slice(&0u16.to_le_bytes());
    payload[16..payload_len].copy_from_slice(path);
    Ok(encode_into(
        buf,
        FilerCmd::Read as u32,
        0,
        &payload[..payload_len],
        &[],
    )?)
}

fn decode_path_payload(data: &[u8]) -> Result<&[u8], FilerError> {
    if data.len() < FILER_PATH_HEADER_SIZE {
        return Err(FilerError::PayloadLengthMismatch {
            expected: FILER_PATH_HEADER_SIZE,
            got: data.len(),
        });
    }
    let version = u16::from_le_bytes([data[0], data[1]]);
    if version != ABI_PROTOCOL_VERSION {
        return Err(FilerError::Abi(AbiError::VersionMismatch));
    }
    let path_len = u16::from_le_bytes([data[2], data[3]]) as usize;
    let expected = FILER_PATH_HEADER_SIZE
        .checked_add(path_len)
        .ok_or(FilerError::InvalidLength)?;
    if data.len() != expected {
        return Err(FilerError::PayloadLengthMismatch {
            expected,
            got: data.len(),
        });
    }
    let path = &data[FILER_PATH_HEADER_SIZE..];
    validate_path_bytes(path).map_err(FilerError::InvalidPath)?;
    Ok(path)
}

fn decode_read_payload(data: &[u8]) -> Result<(&[u8], u64, usize), FilerError> {
    if data.len() < FILER_READ_HEADER_SIZE {
        return Err(FilerError::PayloadLengthMismatch {
            expected: FILER_READ_HEADER_SIZE,
            got: data.len(),
        });
    }
    let version = u16::from_le_bytes([data[0], data[1]]);
    if version != ABI_PROTOCOL_VERSION {
        return Err(FilerError::Abi(AbiError::VersionMismatch));
    }
    let path_len = u16::from_le_bytes([data[2], data[3]]) as usize;
    let offset = u64::from_le_bytes([
        data[4], data[5], data[6], data[7], data[8], data[9], data[10], data[11],
    ]);
    let read_len = u16::from_le_bytes([data[12], data[13]]) as usize;
    let reserved = u16::from_le_bytes([data[14], data[15]]);
    if reserved != 0 {
        return Err(FilerError::Abi(AbiError::ReservedNonZero));
    }
    if read_len == 0 || read_len > FILER_MAX_READ_BYTES {
        return Err(FilerError::InvalidLength);
    }
    let expected = FILER_READ_HEADER_SIZE
        .checked_add(path_len)
        .ok_or(FilerError::InvalidLength)?;
    if data.len() != expected {
        return Err(FilerError::PayloadLengthMismatch {
            expected,
            got: data.len(),
        });
    }
    let path = &data[FILER_READ_HEADER_SIZE..];
    validate_path_bytes(path).map_err(FilerError::InvalidPath)?;
    Ok((path, offset, read_len))
}

fn decode_response<'a>(
    buf: &'a TlsIpcBuffer,
    expected_cmd: FilerCmd,
) -> Result<hipc::HipcMessage<'a>, FilerError> {
    let msg = decode_from(buf)?;
    if msg.cmd_id != expected_cmd as u32 {
        return Err(FilerError::UnexpectedCommand(msg.cmd_id));
    }
    if msg.flags != 0 {
        return Err(FilerError::UnexpectedFlags(msg.flags));
    }
    if msg.handle_count != 0 {
        return Err(FilerError::UnexpectedHandles(msg.handle_count));
    }
    Ok(msg)
}

pub fn decode_list_reply(
    buf: &TlsIpcBuffer,
    out: &mut [FilerDirEntry],
) -> Result<usize, FilerError> {
    let msg = decode_response(buf, FilerCmd::List)?;
    if msg.data.len() < FILER_LIST_HEADER_SIZE {
        return Err(FilerError::PayloadLengthMismatch {
            expected: FILER_LIST_HEADER_SIZE,
            got: msg.data.len(),
        });
    }
    let header = FilerListHeader::decode(&msg.data[..FILER_LIST_HEADER_SIZE])?;
    let count = header.entry_count as usize;
    let expected = FILER_LIST_HEADER_SIZE + count * FILER_DIRENT_SIZE;
    if msg.data.len() != expected {
        return Err(FilerError::PayloadLengthMismatch {
            expected,
            got: msg.data.len(),
        });
    }
    if count > out.len() {
        return Err(FilerError::BufferTooSmall);
    }

    let mut decoded = [FilerDirEntry::empty(); FILER_MAX_LIST_ENTRIES];
    for (index, slot) in decoded.iter_mut().enumerate().take(count) {
        let start = FILER_LIST_HEADER_SIZE + index * FILER_DIRENT_SIZE;
        let end = start + FILER_DIRENT_SIZE;
        *slot = FilerDirEntry::decode(&msg.data[start..end])?;
    }
    out[..count].copy_from_slice(&decoded[..count]);
    Ok(count)
}

pub fn decode_stat_reply(buf: &TlsIpcBuffer) -> Result<FilerStatReply, FilerError> {
    let msg = decode_response(buf, FilerCmd::Stat)?;
    if msg.data.len() != FILER_STAT_SIZE {
        return Err(FilerError::PayloadLengthMismatch {
            expected: FILER_STAT_SIZE,
            got: msg.data.len(),
        });
    }
    Ok(FilerStatReply::decode(msg.data)?)
}

pub fn decode_read_reply(buf: &TlsIpcBuffer, out: &mut [u8]) -> Result<usize, FilerError> {
    let msg = decode_response(buf, FilerCmd::Read)?;
    if msg.data.len() < 4 {
        return Err(FilerError::PayloadLengthMismatch {
            expected: 4,
            got: msg.data.len(),
        });
    }
    let version = u16::from_le_bytes([msg.data[0], msg.data[1]]);
    if version != ABI_PROTOCOL_VERSION {
        return Err(FilerError::Abi(AbiError::VersionMismatch));
    }
    let data_len = u16::from_le_bytes([msg.data[2], msg.data[3]]) as usize;
    if data_len > FILER_MAX_READ_BYTES || msg.data.len() != 4 + data_len {
        return Err(FilerError::PayloadLengthMismatch {
            expected: 4 + data_len,
            got: msg.data.len(),
        });
    }
    if data_len > out.len() {
        return Err(FilerError::BufferTooSmall);
    }
    out[..data_len].copy_from_slice(&msg.data[4..]);
    Ok(data_len)
}

/// Rights passed here MUST be resolved from the kernel CapTable, never from IPC payload.
pub fn handle_request(
    req_buf: &TlsIpcBuffer,
    resp_buf: &mut TlsIpcBuffer,
    caller_rights: Rights,
    store: &FilerStore,
) -> Result<usize, FilerError> {
    let msg = decode_from(req_buf)?;
    if msg.flags != 0 {
        return Err(FilerError::UnexpectedFlags(msg.flags));
    }
    if msg.handle_count != 0 {
        return Err(FilerError::UnexpectedHandles(msg.handle_count));
    }

    if msg.cmd_id == FILER_WRITE_RESERVED_CMD_ID {
        if !caller_rights.contains(FILER_WRITE_RIGHTS) {
            return Err(FilerError::AccessDenied);
        }
        return Err(FilerError::UnsupportedWrite);
    }

    let cmd = FilerCmd::from_raw(msg.cmd_id).ok_or(FilerError::UnexpectedCommand(msg.cmd_id))?;
    check_read_rights(caller_rights)?;

    match cmd {
        FilerCmd::List => {
            let path = decode_path_payload(msg.data)?;
            let mut entries = [FilerDirEntry::empty(); FILER_MAX_LIST_ENTRIES];
            let count = store.list(path, &mut entries)?;
            let mut payload = [0u8; FILER_LIST_REPLY_MAX_SIZE];
            FilerListHeader::new(count as u16).encode(&mut payload[..FILER_LIST_HEADER_SIZE])?;
            let mut offset = FILER_LIST_HEADER_SIZE;
            for entry in entries.iter().take(count) {
                entry.encode(&mut payload[offset..offset + FILER_DIRENT_SIZE])?;
                offset += FILER_DIRENT_SIZE;
            }
            Ok(encode_into(
                resp_buf,
                cmd as u32,
                0,
                &payload[..offset],
                &[],
            )?)
        }
        FilerCmd::Stat => {
            let path = decode_path_payload(msg.data)?;
            let stat = store.stat(path)?;
            let mut payload = [0u8; FILER_STAT_SIZE];
            stat.encode(&mut payload)?;
            Ok(encode_into(resp_buf, cmd as u32, 0, &payload, &[])?)
        }
        FilerCmd::Read => {
            let (path, offset, read_len) = decode_read_payload(msg.data)?;
            let mut bytes = [0u8; FILER_MAX_READ_BYTES];
            let count = store.read(path, offset, &mut bytes[..read_len])?;
            let mut payload = [0u8; FILER_READ_REPLY_MAX_SIZE];
            payload[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
            payload[2..4].copy_from_slice(&(count as u16).to_le_bytes());
            payload[4..4 + count].copy_from_slice(&bytes[..count]);
            Ok(encode_into(
                resp_buf,
                cmd as u32,
                0,
                &payload[..4 + count],
                &[],
            )?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cap::{CapTable, KernelObjectId, ObjectKind};

    fn resolve_read_rights() -> (CapTable<2>, cap::Handle, Rights) {
        let mut table = CapTable::<2>::new();
        let handle = table
            .insert(KernelObjectId(0xF11E), ObjectKind::Service, Rights::READ)
            .unwrap();
        let (_, _, rights) = table.resolve(handle, Rights::READ).unwrap();
        (table, handle, rights)
    }

    #[test]
    fn list_stat_and_read_roundtrip_from_memory_fixture() {
        let (table, handle, rights) = resolve_read_rights();
        let store = FilerStore::new();
        let mut request = TlsIpcBuffer::new();
        let mut response = TlsIpcBuffer::new();

        encode_list(&mut request, b"/", rights).unwrap();
        handle_request(&request, &mut response, rights, &store).unwrap();
        let mut entries = [FilerDirEntry::empty(); FILER_MAX_LIST_ENTRIES];
        let count = decode_list_reply(&response, &mut entries).unwrap();
        assert_eq!(count, 2);
        assert_eq!(entries[0].name(), b"README.TXT");
        assert_eq!(entries[1].name(), b"DOCS");
        assert!(entries[0].readonly() && entries[1].readonly());
        assert_eq!(entries[1].size(), 0);
        assert_eq!(table.resolve(handle, Rights::READ).unwrap().2, Rights::READ);

        encode_stat(&mut request, b"README.TXT", rights).unwrap();
        handle_request(&request, &mut response, rights, &store).unwrap();
        let stat = decode_stat_reply(&response).unwrap();
        assert_eq!(stat.size(), b"ZERO OS read-only fixture\n".len() as u64);
        assert!(!stat.is_dir());
        assert!(stat.readonly());

        encode_read(&mut request, b"README.TXT", 5, 2, rights).unwrap();
        handle_request(&request, &mut response, rights, &store).unwrap();
        let mut read_buf = [0u8; 8];
        let count = decode_read_reply(&response, &mut read_buf).unwrap();
        assert_eq!(count, 2);
        assert_eq!(&read_buf[..count], b"OS");
    }

    #[test]
    fn cap_table_read_only_handle_rejects_write_without_mutation() {
        let (table, handle, rights) = resolve_read_rights();
        assert_eq!(
            table.resolve(handle, FILER_WRITE_RIGHTS),
            Err(cap::CapError::AccessDenied)
        );

        let store = FilerStore::new();
        let mut request = TlsIpcBuffer::new();
        let mut response = TlsIpcBuffer::new();
        encode_into(
            &mut request,
            FILER_WRITE_RESERVED_CMD_ID,
            0,
            b"forbidden",
            &[],
        )
        .unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::AccessDenied)
        );
        assert_eq!(
            store.stat(b"README.TXT").unwrap().size(),
            b"ZERO OS read-only fixture\n".len() as u64
        );
    }

    #[test]
    fn rejects_traversal_empty_nul_long_and_missing_paths() {
        let store = FilerStore::new();
        let (_, _, rights) = resolve_read_rights();
        let mut request = TlsIpcBuffer::new();
        let mut response = TlsIpcBuffer::new();

        assert_eq!(
            encode_stat(&mut request, b"../README.TXT", rights),
            Err(FilerError::InvalidPath(FilerPathError::Traversal))
        );
        assert_eq!(
            encode_list(&mut request, b"", rights),
            Err(FilerError::InvalidPath(FilerPathError::Empty))
        );
        assert_eq!(
            encode_stat(&mut request, b"bad\0path", rights),
            Err(FilerError::InvalidPath(FilerPathError::NulByte))
        );
        let too_long = [b'a'; FILER_MAX_PATH_BYTES + 1];
        assert_eq!(
            encode_stat(&mut request, &too_long, rights),
            Err(FilerError::InvalidPath(FilerPathError::TooLong))
        );

        let malicious_path = b"../README.TXT";
        let mut raw_payload = [0u8; FILER_PATH_HEADER_SIZE + FILER_MAX_PATH_BYTES];
        raw_payload[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
        raw_payload[2..4].copy_from_slice(&(malicious_path.len() as u16).to_le_bytes());
        raw_payload[4..4 + malicious_path.len()].copy_from_slice(malicious_path);
        encode_into(
            &mut request,
            FilerCmd::Stat as u32,
            0,
            &raw_payload[..4 + malicious_path.len()],
            &[],
        )
        .unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::InvalidPath(FilerPathError::Traversal))
        );

        encode_stat(&mut request, b"MISSING.TXT", rights).unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::NotFound)
        );
        encode_read(&mut request, b"MISSING.TXT", 0, 1, rights).unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::NotFound)
        );
    }

    #[test]
    fn checked_read_bounds_reject_overflow_and_out_of_bounds() {
        let store = FilerStore::new();
        let (_, _, rights) = resolve_read_rights();
        let mut request = TlsIpcBuffer::new();
        let mut response = TlsIpcBuffer::new();

        encode_read(&mut request, b"README.TXT", u64::MAX, 1, rights).unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::OffsetOverflow)
        );
        encode_read(&mut request, b"README.TXT", 25, 2, rights).unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::OutOfBounds)
        );
        assert_eq!(
            encode_read(&mut request, b"README.TXT", 0, 0, rights),
            Err(FilerError::InvalidLength)
        );
        assert_eq!(
            encode_read(
                &mut request,
                b"README.TXT",
                0,
                (FILER_MAX_READ_BYTES + 1) as u16,
                rights
            ),
            Err(FilerError::InvalidLength)
        );
    }

    #[test]
    fn missing_directories_and_directory_reads_fail_closed() {
        let store = FilerStore::new();
        let (_, _, rights) = resolve_read_rights();
        let mut request = TlsIpcBuffer::new();
        let mut response = TlsIpcBuffer::new();

        encode_list(&mut request, b"README.TXT", rights).unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::NotDirectory)
        );
        encode_read(&mut request, b"DOCS", 0, 1, rights).unwrap();
        assert_eq!(
            handle_request(&request, &mut response, rights, &store),
            Err(FilerError::IsDirectory)
        );
    }

    #[test]
    fn handler_rejects_missing_read_rights() {
        let store = FilerStore::new();
        let mut request = TlsIpcBuffer::new();
        let mut response = TlsIpcBuffer::new();
        assert_eq!(
            encode_list(&mut request, b"/", Rights::WRITE),
            Err(FilerError::AccessDenied)
        );
        encode_into(
            &mut request,
            FilerCmd::List as u32,
            0,
            &[ABI_PROTOCOL_VERSION as u8, 0, 1, 0, b'/'],
            &[],
        )
        .unwrap();
        assert_eq!(
            handle_request(&request, &mut response, Rights::NONE, &store),
            Err(FilerError::AccessDenied)
        );
    }
}
