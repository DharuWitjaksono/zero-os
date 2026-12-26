//! `zero-term` — local text terminal & command parser model (Stage 7d, app #2).
//!
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, heap-free, host-testable.
//! Communicates exclusively over bounded `0x100` `hipc` messages using
//! `zero_abi::term` contracts and requires `Rights::READ | Rights::WRITE`.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use hipc::{decode_from, encode_into, TlsIpcBuffer};
pub use zero_abi::{
    validate_line_bytes, AbiError, Rights, TermCmd, TermReply, TermStatus, ABI_PROTOCOL_VERSION,
    TERM_MAX_LINE_BYTES, TERM_REPLY_SIZE,
};

/// Fixed number of lines retained in the heap-free ring scrollback buffer.
pub const TERM_SCROLLBACK_LINES: usize = 16;

/// Minimal rights required for `zero-term` command I/O per Stage 7d spec.
pub const TERM_REQUIRED_RIGHTS: Rights = Rights::READ.union(Rights::WRITE);

const HELP_TEXT: &[u8] = b"cmds: help, clear, echo <text>, version";
const VERSION_TEXT: &[u8] = b"zero-term 0.1.0 (abi v1)";
const UNKNOWN_TEXT: &[u8] = b"err: unknown command";

/// Errors produced by `zero-term` request encoding, handling, or response decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermError {
    Abi(AbiError),
    AccessDenied,
    UnexpectedCommand(u32),
    UnexpectedHandles(usize),
    PayloadLengthMismatch { expected: usize, got: usize },
}

impl From<AbiError> for TermError {
    fn from(err: AbiError) -> Self {
        Self::Abi(err)
    }
}

/// Fixed-capacity ring scrollback buffer (zero heap allocation).
pub struct TermState {
    lines: [[u8; TERM_MAX_LINE_BYTES]; TERM_SCROLLBACK_LINES],
    lens: [u8; TERM_SCROLLBACK_LINES],
    write_idx: usize,
    count: usize,
}

impl Default for TermState {
    fn default() -> Self {
        Self::new()
    }
}

impl TermState {
    pub const fn new() -> Self {
        Self {
            lines: [[0u8; TERM_MAX_LINE_BYTES]; TERM_SCROLLBACK_LINES],
            lens: [0u8; TERM_SCROLLBACK_LINES],
            write_idx: 0,
            count: 0,
        }
    }

    pub const fn line_count(&self) -> usize {
        self.count
    }

    pub fn clear(&mut self) {
        self.lines = [[0u8; TERM_MAX_LINE_BYTES]; TERM_SCROLLBACK_LINES];
        self.lens = [0u8; TERM_SCROLLBACK_LINES];
        self.write_idx = 0;
        self.count = 0;
    }

    fn push_line(&mut self, data: &[u8]) {
        let len = data.len().min(TERM_MAX_LINE_BYTES);
        let slot = &mut self.lines[self.write_idx];
        slot.fill(0);
        slot[..len].copy_from_slice(&data[..len]);
        self.lens[self.write_idx] = len as u8;
        self.write_idx = (self.write_idx + 1) % TERM_SCROLLBACK_LINES;
        if self.count < TERM_SCROLLBACK_LINES {
            self.count += 1;
        }
    }

    /// Read the most recently pushed line, if any.
    pub fn last_line(&self) -> Option<&[u8]> {
        if self.count == 0 {
            return None;
        }
        let idx = (self.write_idx + TERM_SCROLLBACK_LINES - 1) % TERM_SCROLLBACK_LINES;
        let len = self.lens[idx] as usize;
        Some(&self.lines[idx][..len])
    }

    /// Execute one validated printable ASCII line and record output into scrollback.
    pub fn execute_line<'a>(
        &mut self,
        input: &'a [u8],
    ) -> Result<(TermStatus, &'a [u8]), TermError> {
        validate_line_bytes(input)?;
        let trimmed = trim_ascii_spaces(input);
        if trimmed.is_empty() {
            return Ok((TermStatus::EmptyInput, &[]));
        }

        if trimmed == b"help" {
            self.push_line(HELP_TEXT);
            return Ok((TermStatus::Help, HELP_TEXT));
        }
        if trimmed == b"version" {
            self.push_line(VERSION_TEXT);
            return Ok((TermStatus::Version, VERSION_TEXT));
        }
        if trimmed == b"clear" {
            self.clear();
            return Ok((TermStatus::Cleared, &[]));
        }
        if let Some(rest) = strip_prefix_bytes(trimmed, b"echo ") {
            let arg = trim_ascii_spaces(rest);
            if arg.is_empty() {
                return Ok((TermStatus::EmptyInput, &[]));
            }
            self.push_line(arg);
            return Ok((TermStatus::Ok, arg));
        }

        self.push_line(UNKNOWN_TEXT);
        Ok((TermStatus::UnknownCommand, UNKNOWN_TEXT))
    }
}

fn trim_ascii_spaces(mut s: &[u8]) -> &[u8] {
    while let Some((&first, rest)) = s.split_first() {
        if first == b' ' {
            s = rest;
        } else {
            break;
        }
    }
    while let Some((&last, rest)) = s.split_last() {
        if last == b' ' {
            s = rest;
        } else {
            break;
        }
    }
    s
}

fn strip_prefix_bytes<'a>(s: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    if s.len() >= prefix.len() && &s[..prefix.len()] == prefix {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn require_rw(caller_rights: Rights) -> Result<(), TermError> {
    if !caller_rights.contains(TERM_REQUIRED_RIGHTS) {
        return Err(TermError::AccessDenied);
    }
    Ok(())
}

/// Encode a `zero-term` HIPC request into `buf`.
pub fn encode_request(
    buf: &mut TlsIpcBuffer,
    cmd: TermCmd,
    payload: &[u8],
    caller_rights: Rights,
) -> Result<usize, TermError> {
    require_rw(caller_rights)?;
    match cmd {
        TermCmd::SubmitLine => {
            validate_line_bytes(payload)?;
        }
        TermCmd::ClearBuffer | TermCmd::ReadLineCount => {
            if !payload.is_empty() {
                return Err(TermError::PayloadLengthMismatch {
                    expected: 0,
                    got: payload.len(),
                });
            }
        }
    }
    Ok(encode_into(buf, cmd as u32, 0, payload, &[])?)
}

/// Handle a `zero-term` HIPC request from `req_buf` and write the validated reply into `resp_buf`.
pub fn handle_request(
    req_buf: &TlsIpcBuffer,
    resp_buf: &mut TlsIpcBuffer,
    caller_rights: Rights,
    state: &mut TermState,
) -> Result<usize, TermError> {
    require_rw(caller_rights)?;
    let msg = decode_from(req_buf)?;
    let cmd = TermCmd::from_raw(msg.cmd_id).ok_or(TermError::UnexpectedCommand(msg.cmd_id))?;
    if msg.handle_count != 0 {
        return Err(TermError::UnexpectedHandles(msg.handle_count));
    }

    let mut out_buf = [0u8; TERM_REPLY_SIZE + TERM_MAX_LINE_BYTES];
    match cmd {
        TermCmd::SubmitLine => {
            let (status, out_line) = state.execute_line(msg.data)?;
            let reply = TermReply::new(status, state.line_count() as u32, out_line.len() as u32);
            let hdr_len = reply.encode(&mut out_buf[..TERM_REPLY_SIZE])?;
            out_buf[hdr_len..hdr_len + out_line.len()].copy_from_slice(out_line);
            Ok(encode_into(
                resp_buf,
                cmd as u32,
                0,
                &out_buf[..hdr_len + out_line.len()],
                &[],
            )?)
        }
        TermCmd::ClearBuffer => {
            if !msg.data.is_empty() {
                return Err(TermError::PayloadLengthMismatch {
                    expected: 0,
                    got: msg.data.len(),
                });
            }
            state.clear();
            let reply = TermReply::new(TermStatus::Cleared, 0, 0);
            let hdr_len = reply.encode(&mut out_buf[..TERM_REPLY_SIZE])?;
            Ok(encode_into(
                resp_buf,
                cmd as u32,
                0,
                &out_buf[..hdr_len],
                &[],
            )?)
        }
        TermCmd::ReadLineCount => {
            if !msg.data.is_empty() {
                return Err(TermError::PayloadLengthMismatch {
                    expected: 0,
                    got: msg.data.len(),
                });
            }
            let count_bytes = (state.line_count() as u32).to_le_bytes();
            Ok(encode_into(resp_buf, cmd as u32, 0, &count_bytes, &[])?)
        }
    }
}

/// Decode and validate a `TermReply` + inline output bytes from `resp_buf`.
pub fn decode_reply(
    resp_buf: &TlsIpcBuffer,
    expected_cmd: TermCmd,
) -> Result<(TermReply, &[u8]), TermError> {
    let msg = decode_from(resp_buf)?;
    if msg.cmd_id != expected_cmd as u32 {
        return Err(TermError::UnexpectedCommand(msg.cmd_id));
    }
    if msg.handle_count != 0 {
        return Err(TermError::UnexpectedHandles(msg.handle_count));
    }
    let reply = TermReply::decode(msg.data)?;
    let expected_len = TERM_REPLY_SIZE + reply.output_len as usize;
    if msg.data.len() != expected_len {
        return Err(TermError::PayloadLengthMismatch {
            expected: expected_len,
            got: msg.data.len(),
        });
    }
    Ok((reply, &msg.data[TERM_REPLY_SIZE..expected_len]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_help_version_clear_roundtrip() {
        let mut state = TermState::new();
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();

        encode_request(
            &mut req,
            TermCmd::SubmitLine,
            b"echo hello zero",
            TERM_REQUIRED_RIGHTS,
        )
        .unwrap();
        handle_request(&req, &mut resp, TERM_REQUIRED_RIGHTS, &mut state).unwrap();
        let (reply, out) = decode_reply(&resp, TermCmd::SubmitLine).unwrap();
        assert_eq!(reply.status, TermStatus::Ok as u32);
        assert_eq!(reply.line_count, 1);
        assert_eq!(out, b"hello zero");
        assert_eq!(state.last_line(), Some(&b"hello zero"[..]));

        encode_request(
            &mut req,
            TermCmd::SubmitLine,
            b"version",
            TERM_REQUIRED_RIGHTS,
        )
        .unwrap();
        handle_request(&req, &mut resp, TERM_REQUIRED_RIGHTS, &mut state).unwrap();
        let (reply, out) = decode_reply(&resp, TermCmd::SubmitLine).unwrap();
        assert_eq!(reply.status, TermStatus::Version as u32);
        assert_eq!(reply.line_count, 2);
        assert_eq!(out, VERSION_TEXT);

        encode_request(&mut req, TermCmd::SubmitLine, b"help", TERM_REQUIRED_RIGHTS).unwrap();
        handle_request(&req, &mut resp, TERM_REQUIRED_RIGHTS, &mut state).unwrap();
        let (reply, out) = decode_reply(&resp, TermCmd::SubmitLine).unwrap();
        assert_eq!(reply.status, TermStatus::Help as u32);
        assert_eq!(reply.line_count, 3);
        assert_eq!(out, HELP_TEXT);

        encode_request(&mut req, TermCmd::ReadLineCount, &[], TERM_REQUIRED_RIGHTS).unwrap();
        handle_request(&req, &mut resp, TERM_REQUIRED_RIGHTS, &mut state).unwrap();
        let msg = decode_from(&resp).unwrap();
        assert_eq!(msg.data, 3u32.to_le_bytes());

        encode_request(&mut req, TermCmd::ClearBuffer, &[], TERM_REQUIRED_RIGHTS).unwrap();
        handle_request(&req, &mut resp, TERM_REQUIRED_RIGHTS, &mut state).unwrap();
        let (reply, out) = decode_reply(&resp, TermCmd::ClearBuffer).unwrap();
        assert_eq!(reply.status, TermStatus::Cleared as u32);
        assert_eq!(reply.line_count, 0);
        assert!(out.is_empty());
        assert_eq!(state.last_line(), None);
    }

    #[test]
    fn rejects_insufficient_rights_fail_closed() {
        let mut state = TermState::new();
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();

        assert_eq!(
            encode_request(&mut req, TermCmd::SubmitLine, b"help", Rights::READ),
            Err(TermError::AccessDenied)
        );
        assert_eq!(
            encode_request(&mut req, TermCmd::SubmitLine, b"help", Rights::WRITE),
            Err(TermError::AccessDenied)
        );

        encode_request(&mut req, TermCmd::SubmitLine, b"help", TERM_REQUIRED_RIGHTS).unwrap();
        assert_eq!(
            handle_request(&req, &mut resp, Rights::READ, &mut state),
            Err(TermError::AccessDenied)
        );
    }

    #[test]
    fn rejects_invalid_lines_and_unknown_commands() {
        let mut state = TermState::new();
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();

        assert_eq!(
            encode_request(&mut req, TermCmd::SubmitLine, b"", TERM_REQUIRED_RIGHTS),
            Err(TermError::Abi(AbiError::ZeroLength))
        );
        assert_eq!(
            encode_request(
                &mut req,
                TermCmd::SubmitLine,
                &[b'a'; TERM_MAX_LINE_BYTES + 1],
                TERM_REQUIRED_RIGHTS
            ),
            Err(TermError::Abi(AbiError::DataTooLarge))
        );
        assert_eq!(
            encode_request(&mut req, TermCmd::SubmitLine, b"hi\n", TERM_REQUIRED_RIGHTS),
            Err(TermError::Abi(AbiError::InvalidValue))
        );
        assert_eq!(
            encode_request(&mut req, TermCmd::SubmitLine, b"hi\0", TERM_REQUIRED_RIGHTS),
            Err(TermError::Abi(AbiError::InvalidValue))
        );

        encode_request(
            &mut req,
            TermCmd::SubmitLine,
            b"rm -rf /",
            TERM_REQUIRED_RIGHTS,
        )
        .unwrap();
        handle_request(&req, &mut resp, TERM_REQUIRED_RIGHTS, &mut state).unwrap();
        let (reply, out) = decode_reply(&resp, TermCmd::SubmitLine).unwrap();
        assert_eq!(reply.status, TermStatus::UnknownCommand as u32);
        assert_eq!(out, UNKNOWN_TEXT);
    }

    #[test]
    fn scrollback_ring_wraps_at_capacity() {
        let mut state = TermState::new();
        for i in 0..(TERM_SCROLLBACK_LINES + 5) {
            let line = if i % 2 == 0 {
                b"help".as_slice()
            } else {
                b"version".as_slice()
            };
            state.execute_line(line).unwrap();
        }
        assert_eq!(state.line_count(), TERM_SCROLLBACK_LINES);
        assert_eq!(state.last_line(), Some(HELP_TEXT));
    }

    #[test]
    fn rejects_corrupt_reply_fields_fail_closed() {
        let mut buf = [0u8; TERM_REPLY_SIZE];
        let valid = TermReply::new(TermStatus::Ok, 1, 4);
        valid.encode(&mut buf).unwrap();
        assert_eq!(TermReply::decode(&buf), Ok(valid));

        let mut bad_ver = buf;
        bad_ver[0..2].copy_from_slice(&(ABI_PROTOCOL_VERSION + 1).to_le_bytes());
        assert_eq!(TermReply::decode(&bad_ver), Err(AbiError::VersionMismatch));

        let mut bad_res = buf;
        bad_res[2..4].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(TermReply::decode(&bad_res), Err(AbiError::ReservedNonZero));

        let mut bad_status = buf;
        bad_status[4..8].copy_from_slice(&99u32.to_le_bytes());
        assert_eq!(TermReply::decode(&bad_status), Err(AbiError::InvalidValue));

        let mut bad_len = buf;
        bad_len[12..16].copy_from_slice(&(TERM_MAX_LINE_BYTES as u32 + 1).to_le_bytes());
        assert_eq!(TermReply::decode(&bad_len), Err(AbiError::DataTooLarge));
    }
}
