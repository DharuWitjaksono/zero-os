//! `zero-settings` — bounded in-memory settings service model (Stage 7d, app #3).
//!
//! Strictly locked to 3 keys (`appearance`, `high_contrast`, `reduced_motion`).
//! Pure `#![no_std]`, `#![forbid(unsafe_code)]`, heap-free, host-testable.
//! Communicates exclusively over bounded `0x100` `hipc` messages using
//! `zero_abi::settings` contracts. Zero silent clamping: every invalid value
//! or unknown key fails closed with an explicit error.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use hipc::{decode_from, encode_into, TlsIpcBuffer};
pub use zero_abi::{
    AbiError, Appearance, Rights, SettingKey, SettingsCmd, SettingsEntry, ABI_PROTOCOL_VERSION,
    SETTINGS_ENTRY_SIZE,
};

/// Minimal rights required for `SettingsCmd::Get`.
pub const SETTINGS_READ_RIGHTS: Rights = Rights::READ;

/// Minimal rights required for `SettingsCmd::Set`.
pub const SETTINGS_WRITE_RIGHTS: Rights = Rights::READ.union(Rights::WRITE);

/// Errors produced by `zero-settings` request encoding, handling, or reply decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsError {
    Abi(AbiError),
    AccessDenied,
    UnexpectedCommand(u32),
    UnknownKey(u16),
    InvalidValue,
    UnexpectedHandles(usize),
    PayloadLengthMismatch { expected: usize, got: usize },
}

impl From<AbiError> for SettingsError {
    fn from(err: AbiError) -> Self {
        Self::Abi(err)
    }
}

/// In-memory store for the 3 locked Stage 7d keys (disk persistence is `[DEFER]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingsStore {
    appearance: Appearance,
    high_contrast: bool,
    reduced_motion: bool,
}

impl Default for SettingsStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsStore {
    pub const fn new() -> Self {
        Self {
            appearance: Appearance::Dark,
            high_contrast: false,
            reduced_motion: false,
        }
    }

    pub const fn get(&self, key: SettingKey) -> u8 {
        match key {
            SettingKey::Appearance => self.appearance as u8,
            SettingKey::HighContrast => self.high_contrast as u8,
            SettingKey::ReducedMotion => self.reduced_motion as u8,
        }
    }

    /// Update one key strictly after validation (never clamps, never mutates on error).
    pub fn set(&mut self, key: SettingKey, value: u8) -> Result<(), SettingsError> {
        key.validate_value(value)
            .map_err(|_| SettingsError::InvalidValue)?;
        match key {
            SettingKey::Appearance => {
                self.appearance = Appearance::from_raw(value).ok_or(SettingsError::InvalidValue)?;
            }
            SettingKey::HighContrast => {
                self.high_contrast = value == 1;
            }
            SettingKey::ReducedMotion => {
                self.reduced_motion = value == 1;
            }
        }
        Ok(())
    }
}

/// Encode a `SettingsCmd::Get` request carrying the 2-byte `SettingKey` (`u16` LE).
pub fn encode_get(
    buf: &mut TlsIpcBuffer,
    key: SettingKey,
    caller_rights: Rights,
) -> Result<usize, SettingsError> {
    if !caller_rights.contains(SETTINGS_READ_RIGHTS) {
        return Err(SettingsError::AccessDenied);
    }
    let key_bytes = (key as u16).to_le_bytes();
    Ok(encode_into(
        buf,
        SettingsCmd::Get as u32,
        0,
        &key_bytes,
        &[],
    )?)
}

/// Encode a `SettingsCmd::Set` request carrying a validated 8-byte `SettingsEntry`.
pub fn encode_set(
    buf: &mut TlsIpcBuffer,
    key: SettingKey,
    value: u8,
    caller_rights: Rights,
) -> Result<usize, SettingsError> {
    if !caller_rights.contains(SETTINGS_WRITE_RIGHTS) {
        return Err(SettingsError::AccessDenied);
    }
    key.validate_value(value)
        .map_err(|_| SettingsError::InvalidValue)?;
    let entry = SettingsEntry::new(key, value);
    let mut raw = [0u8; SETTINGS_ENTRY_SIZE];
    entry.encode(&mut raw)?;
    Ok(encode_into(buf, SettingsCmd::Set as u32, 0, &raw, &[])?)
}

/// Handle a `zero-settings` HIPC request from `req_buf` into `resp_buf`.
///
/// `caller_rights` MUST be derived from the kernel `CapTable`, never from IPC payload.
pub fn handle_request(
    req_buf: &TlsIpcBuffer,
    resp_buf: &mut TlsIpcBuffer,
    caller_rights: Rights,
    store: &mut SettingsStore,
) -> Result<usize, SettingsError> {
    let msg = decode_from(req_buf)?;
    let cmd =
        SettingsCmd::from_raw(msg.cmd_id).ok_or(SettingsError::UnexpectedCommand(msg.cmd_id))?;
    if msg.handle_count != 0 {
        return Err(SettingsError::UnexpectedHandles(msg.handle_count));
    }

    match cmd {
        SettingsCmd::Get => {
            if !caller_rights.contains(SETTINGS_READ_RIGHTS) {
                return Err(SettingsError::AccessDenied);
            }
            if msg.data.len() != 2 {
                return Err(SettingsError::PayloadLengthMismatch {
                    expected: 2,
                    got: msg.data.len(),
                });
            }
            let raw_key = u16::from_le_bytes([msg.data[0], msg.data[1]]);
            let key = SettingKey::from_raw(raw_key).ok_or(SettingsError::UnknownKey(raw_key))?;
            let entry = SettingsEntry::new(key, store.get(key));
            let mut raw = [0u8; SETTINGS_ENTRY_SIZE];
            entry.encode(&mut raw)?;
            Ok(encode_into(resp_buf, cmd as u32, 0, &raw, &[])?)
        }
        SettingsCmd::Set => {
            if !caller_rights.contains(SETTINGS_WRITE_RIGHTS) {
                return Err(SettingsError::AccessDenied);
            }
            if msg.data.len() != SETTINGS_ENTRY_SIZE {
                return Err(SettingsError::PayloadLengthMismatch {
                    expected: SETTINGS_ENTRY_SIZE,
                    got: msg.data.len(),
                });
            }
            let version = u16::from_le_bytes([msg.data[0], msg.data[1]]);
            if version != ABI_PROTOCOL_VERSION {
                return Err(SettingsError::Abi(AbiError::VersionMismatch));
            }
            let raw_key = u16::from_le_bytes([msg.data[2], msg.data[3]]);
            let key = SettingKey::from_raw(raw_key).ok_or(SettingsError::UnknownKey(raw_key))?;
            let value = msg.data[4];
            if msg.data[5] != 0 || msg.data[6] != 0 || msg.data[7] != 0 {
                return Err(SettingsError::Abi(AbiError::ReservedNonZero));
            }
            store.set(key, value)?;
            let entry = SettingsEntry::new(key, store.get(key));
            let mut raw = [0u8; SETTINGS_ENTRY_SIZE];
            entry.encode(&mut raw)?;
            Ok(encode_into(resp_buf, cmd as u32, 0, &raw, &[])?)
        }
    }
}

/// Decode and validate a `SettingsEntry` reply from `resp_buf`.
pub fn decode_reply(
    resp_buf: &TlsIpcBuffer,
    expected_cmd: SettingsCmd,
) -> Result<SettingsEntry, SettingsError> {
    let msg = decode_from(resp_buf)?;
    if msg.cmd_id != expected_cmd as u32 {
        return Err(SettingsError::UnexpectedCommand(msg.cmd_id));
    }
    if msg.handle_count != 0 {
        return Err(SettingsError::UnexpectedHandles(msg.handle_count));
    }
    if msg.data.len() != SETTINGS_ENTRY_SIZE {
        return Err(SettingsError::PayloadLengthMismatch {
            expected: SETTINGS_ENTRY_SIZE,
            got: msg.data.len(),
        });
    }
    Ok(SettingsEntry::decode(msg.data)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_and_set_all_three_keys_roundtrip() {
        let mut store = SettingsStore::new();
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();

        // Defaults
        encode_get(&mut req, SettingKey::Appearance, SETTINGS_READ_RIGHTS).unwrap();
        handle_request(&req, &mut resp, SETTINGS_READ_RIGHTS, &mut store).unwrap();
        let reply = decode_reply(&resp, SettingsCmd::Get).unwrap();
        assert_eq!(reply.value, Appearance::Dark as u8);

        // Set Appearance -> Opaque (2)
        encode_set(
            &mut req,
            SettingKey::Appearance,
            Appearance::Opaque as u8,
            SETTINGS_WRITE_RIGHTS,
        )
        .unwrap();
        handle_request(&req, &mut resp, SETTINGS_WRITE_RIGHTS, &mut store).unwrap();
        assert_eq!(decode_reply(&resp, SettingsCmd::Set).unwrap().value, 2);

        // Set HighContrast -> 1
        encode_set(&mut req, SettingKey::HighContrast, 1, SETTINGS_WRITE_RIGHTS).unwrap();
        handle_request(&req, &mut resp, SETTINGS_WRITE_RIGHTS, &mut store).unwrap();
        assert_eq!(decode_reply(&resp, SettingsCmd::Set).unwrap().value, 1);

        // Set ReducedMotion -> 1
        encode_set(
            &mut req,
            SettingKey::ReducedMotion,
            1,
            SETTINGS_WRITE_RIGHTS,
        )
        .unwrap();
        handle_request(&req, &mut resp, SETTINGS_WRITE_RIGHTS, &mut store).unwrap();
        assert_eq!(decode_reply(&resp, SettingsCmd::Set).unwrap().value, 1);

        // Verify via Get
        encode_get(&mut req, SettingKey::HighContrast, SETTINGS_READ_RIGHTS).unwrap();
        handle_request(&req, &mut resp, SETTINGS_READ_RIGHTS, &mut store).unwrap();
        assert_eq!(decode_reply(&resp, SettingsCmd::Get).unwrap().value, 1);
    }

    #[test]
    fn rejects_insufficient_rights_fail_closed() {
        let mut store = SettingsStore::new();
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();

        assert_eq!(
            encode_set(&mut req, SettingKey::Appearance, 0, Rights::READ),
            Err(SettingsError::AccessDenied)
        );
        assert_eq!(
            encode_get(&mut req, SettingKey::Appearance, Rights::WRITE),
            Err(SettingsError::AccessDenied)
        );

        encode_set(&mut req, SettingKey::Appearance, 0, SETTINGS_WRITE_RIGHTS).unwrap();
        assert_eq!(
            handle_request(&req, &mut resp, Rights::READ, &mut store),
            Err(SettingsError::AccessDenied)
        );
        assert_eq!(store.get(SettingKey::Appearance), Appearance::Dark as u8);
    }

    #[test]
    fn rejects_unknown_keys_and_out_of_range_values_without_clamping() {
        let mut store = SettingsStore::new();
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();

        assert_eq!(
            encode_set(&mut req, SettingKey::Appearance, 3, SETTINGS_WRITE_RIGHTS),
            Err(SettingsError::InvalidValue)
        );
        assert_eq!(
            encode_set(&mut req, SettingKey::HighContrast, 2, SETTINGS_WRITE_RIGHTS),
            Err(SettingsError::InvalidValue)
        );
        assert_eq!(
            encode_set(
                &mut req,
                SettingKey::ReducedMotion,
                2,
                SETTINGS_WRITE_RIGHTS
            ),
            Err(SettingsError::InvalidValue)
        );

        // Raw wire unknown key on Get
        encode_into(
            &mut req,
            SettingsCmd::Get as u32,
            0,
            &99u16.to_le_bytes(),
            &[],
        )
        .unwrap();
        assert_eq!(
            handle_request(&req, &mut resp, SETTINGS_READ_RIGHTS, &mut store),
            Err(SettingsError::UnknownKey(99))
        );

        // Raw wire unknown key on Set
        let mut bad_key = [0u8; SETTINGS_ENTRY_SIZE];
        bad_key[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
        bad_key[2..4].copy_from_slice(&42u16.to_le_bytes());
        encode_into(&mut req, SettingsCmd::Set as u32, 0, &bad_key, &[]).unwrap();
        assert_eq!(
            handle_request(&req, &mut resp, SETTINGS_WRITE_RIGHTS, &mut store),
            Err(SettingsError::UnknownKey(42))
        );

        // Raw wire out-of-range value on Set must fail closed & leave store unchanged
        let mut bad_val = [0u8; SETTINGS_ENTRY_SIZE];
        bad_val[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
        bad_val[2..4].copy_from_slice(&(SettingKey::Appearance as u16).to_le_bytes());
        bad_val[4] = 9;
        encode_into(&mut req, SettingsCmd::Set as u32, 0, &bad_val, &[]).unwrap();
        assert_eq!(
            handle_request(&req, &mut resp, SETTINGS_WRITE_RIGHTS, &mut store),
            Err(SettingsError::InvalidValue)
        );
        assert_eq!(store.get(SettingKey::Appearance), Appearance::Dark as u8);
    }

    #[test]
    fn rejects_corrupt_header_fields_fail_closed() {
        let mut store = SettingsStore::new();
        let mut req = TlsIpcBuffer::new();
        let mut resp = TlsIpcBuffer::new();

        let mut bad_ver = [0u8; SETTINGS_ENTRY_SIZE];
        bad_ver[0..2].copy_from_slice(&(ABI_PROTOCOL_VERSION + 1).to_le_bytes());
        bad_ver[2..4].copy_from_slice(&(SettingKey::Appearance as u16).to_le_bytes());
        encode_into(&mut req, SettingsCmd::Set as u32, 0, &bad_ver, &[]).unwrap();
        assert_eq!(
            handle_request(&req, &mut resp, SETTINGS_WRITE_RIGHTS, &mut store),
            Err(SettingsError::Abi(AbiError::VersionMismatch))
        );

        let mut bad_res = [0u8; SETTINGS_ENTRY_SIZE];
        bad_res[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
        bad_res[2..4].copy_from_slice(&(SettingKey::Appearance as u16).to_le_bytes());
        bad_res[7] = 1;
        encode_into(&mut req, SettingsCmd::Set as u32, 0, &bad_res, &[]).unwrap();
        assert_eq!(
            handle_request(&req, &mut resp, SETTINGS_WRITE_RIGHTS, &mut store),
            Err(SettingsError::Abi(AbiError::ReservedNonZero))
        );
    }
}
