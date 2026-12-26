//! `zero-monitor` — read-only system telemetry model (Stage 7d, app #1).
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, heap-free, host-testable.
//! Communicates exclusively over bounded `0x100` `hipc` messages using
//! `zero_abi::monitor` contracts and requires `Rights::READ` only.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use hipc::{decode_from, encode_into, TlsIpcBuffer};
pub use zero_abi::{
    AbiError, MonitorCmd, MonitorSnapshot, Rights, ABI_PROTOCOL_VERSION, MONITOR_SNAPSHOT_SIZE,
};

/// Errors produced by `zero-monitor` query encoding, handling, or response decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorError {
    Abi(AbiError),
    AccessDenied,
    UnexpectedCommand(u32),
    PayloadLengthMismatch { expected: usize, got: usize },
    UnexpectedHandles(usize),
}

impl From<AbiError> for MonitorError {
    fn from(err: AbiError) -> Self {
        Self::Abi(err)
    }
}

/// Encode a read-only `zero-monitor` HIPC query into `buf`.
///
/// Fails closed if `caller_rights` does not contain `Rights::READ`.
pub fn encode_query(
    buf: &mut TlsIpcBuffer,
    cmd: MonitorCmd,
    caller_rights: Rights,
) -> Result<usize, MonitorError> {
    if !caller_rights.contains(Rights::READ) {
        return Err(MonitorError::AccessDenied);
    }
    Ok(encode_into(buf, cmd as u32, 0, &[], &[])?)
}

/// Serve a read-only `zero-monitor` query from `req_buf` into `resp_buf`.
///
/// Enforces `Rights::READ`, valid `zero_abi::HipcHeader`, known `MonitorCmd`,
/// empty request payload / zero handles, and validated `MonitorSnapshot`.
pub fn handle_query(
    req_buf: &TlsIpcBuffer,
    resp_buf: &mut TlsIpcBuffer,
    caller_rights: Rights,
    snapshot: &MonitorSnapshot,
) -> Result<usize, MonitorError> {
    if !caller_rights.contains(Rights::READ) {
        return Err(MonitorError::AccessDenied);
    }
    let msg = decode_from(req_buf)?;
    let cmd =
        MonitorCmd::from_raw(msg.cmd_id).ok_or(MonitorError::UnexpectedCommand(msg.cmd_id))?;
    if msg.handle_count != 0 {
        return Err(MonitorError::UnexpectedHandles(msg.handle_count));
    }
    if !msg.data.is_empty() {
        return Err(MonitorError::PayloadLengthMismatch {
            expected: 0,
            got: msg.data.len(),
        });
    }

    match cmd {
        MonitorCmd::GetSnapshot => {
            let mut raw = [0u8; MONITOR_SNAPSHOT_SIZE];
            let len = snapshot.encode_to(&mut raw)?;
            Ok(encode_into(resp_buf, cmd as u32, 0, &raw[..len], &[])?)
        }
        MonitorCmd::GetServiceCount => {
            snapshot.validate()?;
            let count_bytes = snapshot.service_count.to_le_bytes();
            Ok(encode_into(resp_buf, cmd as u32, 0, &count_bytes, &[])?)
        }
    }
}

/// Decode and validate a `MonitorCmd::GetSnapshot` HIPC response.
pub fn decode_snapshot_response(resp_buf: &TlsIpcBuffer) -> Result<MonitorSnapshot, MonitorError> {
    let msg = decode_from(resp_buf)?;
    if msg.cmd_id != MonitorCmd::GetSnapshot as u32 {
        return Err(MonitorError::UnexpectedCommand(msg.cmd_id));
    }
    if msg.handle_count != 0 {
        return Err(MonitorError::UnexpectedHandles(msg.handle_count));
    }
    if msg.data.len() != MONITOR_SNAPSHOT_SIZE {
        return Err(MonitorError::PayloadLengthMismatch {
            expected: MONITOR_SNAPSHOT_SIZE,
            got: msg.data.len(),
        });
    }
    Ok(MonitorSnapshot::decode_from(msg.data)?)
}

/// Decode a `MonitorCmd::GetServiceCount` HIPC response.
pub fn decode_service_count_response(resp_buf: &TlsIpcBuffer) -> Result<u32, MonitorError> {
    let msg = decode_from(resp_buf)?;
    if msg.cmd_id != MonitorCmd::GetServiceCount as u32 {
        return Err(MonitorError::UnexpectedCommand(msg.cmd_id));
    }
    if msg.handle_count != 0 {
        return Err(MonitorError::UnexpectedHandles(msg.handle_count));
    }
    if msg.data.len() != 4 {
        return Err(MonitorError::PayloadLengthMismatch {
            expected: 4,
            got: msg.data.len(),
        });
    }
    Ok(u32::from_le_bytes([
        msg.data[0],
        msg.data[1],
        msg.data[2],
        msg.data[3],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hipc::{HEADER_SIZE, TLS_IPC_SIZE};

    fn sample_snapshot() -> MonitorSnapshot {
        MonitorSnapshot::new(4, 4, 3, 250_000, 125_000, 1024, 77)
    }

    #[test]
    fn snapshot_query_roundtrip_and_tail_zeroing() {
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();
        resp.bytes.fill(0xAA);

        let snap = sample_snapshot();
        encode_query(&mut req, MonitorCmd::GetSnapshot, Rights::READ).unwrap();
        let written = handle_query(&req, &mut resp, Rights::READ, &snap).unwrap();
        assert_eq!(written, HEADER_SIZE + MONITOR_SNAPSHOT_SIZE);
        assert!(resp.bytes[written..TLS_IPC_SIZE].iter().all(|&b| b == 0));

        let decoded = decode_snapshot_response(&resp).unwrap();
        assert_eq!(decoded, snap);
        assert_eq!(decoded.pmm_used_pages(), 125_000);
        assert_eq!(decoded.pmm_used_percent(), 50);
    }

    #[test]
    fn service_count_query_roundtrip() {
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();
        let snap = sample_snapshot();

        encode_query(&mut req, MonitorCmd::GetServiceCount, Rights::READ).unwrap();
        let written = handle_query(&req, &mut resp, Rights::READ, &snap).unwrap();
        assert_eq!(written, HEADER_SIZE + 4);
        assert_eq!(decode_service_count_response(&resp), Ok(3));
        assert_eq!(
            decode_snapshot_response(&resp),
            Err(MonitorError::UnexpectedCommand(
                MonitorCmd::GetServiceCount as u32
            ))
        );
    }

    #[test]
    fn rejects_missing_read_right_and_invalid_queries() {
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();
        let snap = sample_snapshot();

        assert_eq!(
            encode_query(&mut req, MonitorCmd::GetSnapshot, Rights::NONE),
            Err(MonitorError::AccessDenied)
        );
        assert_eq!(
            encode_query(&mut req, MonitorCmd::GetSnapshot, Rights::WRITE),
            Err(MonitorError::AccessDenied)
        );

        encode_query(&mut req, MonitorCmd::GetSnapshot, Rights::READ).unwrap();
        assert_eq!(
            handle_query(&req, &mut resp, Rights::WRITE, &snap),
            Err(MonitorError::AccessDenied)
        );

        // Unknown command ID rejected.
        encode_into(&mut req, 0x9999, 0, &[], &[]).unwrap();
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &snap),
            Err(MonitorError::UnexpectedCommand(0x9999))
        );

        // Non-empty query payload rejected.
        encode_into(&mut req, MonitorCmd::GetSnapshot as u32, 0, b"x", &[]).unwrap();
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &snap),
            Err(MonitorError::PayloadLengthMismatch {
                expected: 0,
                got: 1
            })
        );

        // Unexpected handle rejected.
        encode_into(&mut req, MonitorCmd::GetSnapshot as u32, 0, &[], &[1]).unwrap();
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &snap),
            Err(MonitorError::UnexpectedHandles(1))
        );
    }

    #[test]
    fn rejects_corrupt_snapshot_fields_fail_closed() {
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();
        encode_query(&mut req, MonitorCmd::GetSnapshot, Rights::READ).unwrap();

        let mut bad_ver = sample_snapshot();
        bad_ver.protocol_version = ABI_PROTOCOL_VERSION + 1;
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &bad_ver),
            Err(MonitorError::Abi(AbiError::VersionMismatch))
        );

        let mut bad_rsv = sample_snapshot();
        bad_rsv.reserved = 1;
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &bad_rsv),
            Err(MonitorError::Abi(AbiError::ReservedNonZero))
        );

        let zero_cpu = MonitorSnapshot::new(0, 4, 0, 100, 50, 0, 0);
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &zero_cpu),
            Err(MonitorError::Abi(AbiError::InvalidValue))
        );

        let bad_madt = MonitorSnapshot::new(4, 2, 0, 100, 50, 0, 0);
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &bad_madt),
            Err(MonitorError::Abi(AbiError::InvalidValue))
        );

        let bad_pmm = MonitorSnapshot::new(1, 1, 0, 100, 101, 0, 0);
        assert_eq!(
            handle_query(&req, &mut resp, Rights::READ, &bad_pmm),
            Err(MonitorError::Abi(AbiError::InvalidValue))
        );
    }

    #[test]
    fn pmm_used_percent_is_overflow_and_zero_safe() {
        let empty = MonitorSnapshot::new(1, 1, 0, 0, 0, 0, 0);
        assert_eq!(empty.pmm_used_percent(), 0);

        let full = MonitorSnapshot::new(1, 1, 0, u64::MAX, 0, 0, 0);
        assert_eq!(full.pmm_used_percent(), 100);

        let half = MonitorSnapshot::new(1, 1, 0, u64::MAX, u64::MAX / 2, 0, 0);
        assert_eq!(half.pmm_used_percent(), 50);
    }
}
