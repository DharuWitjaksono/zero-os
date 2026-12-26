use cap::{CapError, CapTable, KernelObjectId, ObjectKind};
use hipc::{encode_into, TlsIpcBuffer};
use zero_settings::{
    decode_reply, encode_get, encode_set, handle_request, Appearance, Rights, SettingKey,
    SettingsCmd, SettingsError, SettingsStore, ABI_PROTOCOL_VERSION, SETTINGS_ENTRY_SIZE,
    SETTINGS_READ_RIGHTS, SETTINGS_WRITE_RIGHTS,
};

fn snapshot(store: &SettingsStore) -> [u8; 3] {
    [
        store.get(SettingKey::Appearance),
        store.get(SettingKey::HighContrast),
        store.get(SettingKey::ReducedMotion),
    ]
}

fn get_value(
    req: &mut TlsIpcBuffer,
    resp: &mut TlsIpcBuffer,
    store: &mut SettingsStore,
    key: SettingKey,
    caller_rights: Rights,
) -> u8 {
    encode_get(req, key, caller_rights).expect("SETTINGS Get encode failed");
    handle_request(req, resp, caller_rights, store).expect("SETTINGS Get handle failed");
    let reply = decode_reply(resp, SettingsCmd::Get).expect("SETTINGS Get decode failed");
    assert_eq!(reply.key, key as u16, "SETTINGS Get returned wrong key");
    reply.value
}

fn set_value(
    req: &mut TlsIpcBuffer,
    resp: &mut TlsIpcBuffer,
    store: &mut SettingsStore,
    key: SettingKey,
    value: u8,
    caller_rights: Rights,
) {
    encode_set(req, key, value, caller_rights).expect("SETTINGS Set encode failed");
    handle_request(req, resp, caller_rights, store).expect("SETTINGS Set handle failed");
    let reply = decode_reply(resp, SettingsCmd::Set).expect("SETTINGS Set decode failed");
    assert_eq!(reply.key, key as u16, "SETTINGS Set returned wrong key");
    assert_eq!(reply.value, value, "SETTINGS Set returned wrong value");
}

fn encode_raw_set(req: &mut TlsIpcBuffer, raw_key: u16, value: u8) {
    let mut payload = [0u8; SETTINGS_ENTRY_SIZE];
    payload[0..2].copy_from_slice(&ABI_PROTOCOL_VERSION.to_le_bytes());
    payload[2..4].copy_from_slice(&raw_key.to_le_bytes());
    payload[4] = value;
    encode_into(req, SettingsCmd::Set as u32, 0, &payload, &[])
        .expect("SETTINGS raw Set encode failed");
}

fn encode_raw_get(req: &mut TlsIpcBuffer, raw_key: u16) {
    encode_into(req, SettingsCmd::Get as u32, 0, &raw_key.to_le_bytes(), &[])
        .expect("SETTINGS raw Get encode failed");
}

pub fn run_settings_self_test() -> ([u8; 3], bool, bool, bool, bool) {
    // Resolve caller rights from the kernel CapTable; no rights are accepted from IPC payload.
    let mut caps: CapTable<2> = CapTable::new();
    let rw_handle = caps
        .insert(
            KernelObjectId(0x7D01),
            ObjectKind::Channel,
            SETTINGS_WRITE_RIGHTS,
        )
        .expect("SETTINGS rw cap insert failed");
    let ro_handle = caps
        .insert(
            KernelObjectId(0x7D02),
            ObjectKind::Channel,
            SETTINGS_READ_RIGHTS,
        )
        .expect("SETTINGS ro cap insert failed");

    let (rw_object, rw_kind, rw_rights) = caps
        .resolve(rw_handle, SETTINGS_WRITE_RIGHTS)
        .expect("SETTINGS rw cap resolve failed");
    let (ro_object, ro_kind, ro_rights) = caps
        .resolve(ro_handle, SETTINGS_READ_RIGHTS)
        .expect("SETTINGS ro cap resolve failed");
    assert_eq!(rw_object, KernelObjectId(0x7D01));
    assert_eq!(rw_kind, ObjectKind::Channel);
    assert_eq!(ro_object, KernelObjectId(0x7D02));
    assert_eq!(ro_kind, ObjectKind::Channel);

    let cap_ro_reject = matches!(
        caps.resolve(ro_handle, SETTINGS_WRITE_RIGHTS),
        Err(CapError::AccessDenied)
    );
    assert!(
        cap_ro_reject,
        "SETTINGS CapTable accepted write via RO handle"
    );

    let mut store = SettingsStore::new();
    let mut req = TlsIpcBuffer::new();
    let mut resp = TlsIpcBuffer::new();

    // Verify initial Get behavior through the read-only kernel capability.
    assert_eq!(
        get_value(
            &mut req,
            &mut resp,
            &mut store,
            SettingKey::Appearance,
            ro_rights
        ),
        Appearance::Dark as u8
    );
    assert_eq!(
        get_value(
            &mut req,
            &mut resp,
            &mut store,
            SettingKey::HighContrast,
            ro_rights
        ),
        0
    );
    assert_eq!(
        get_value(
            &mut req,
            &mut resp,
            &mut store,
            SettingKey::ReducedMotion,
            ro_rights
        ),
        0
    );

    // Positive Set/Get round-trips for every locked key, using CapTable-derived rights.
    set_value(
        &mut req,
        &mut resp,
        &mut store,
        SettingKey::Appearance,
        Appearance::Opaque as u8,
        rw_rights,
    );
    assert_eq!(
        get_value(
            &mut req,
            &mut resp,
            &mut store,
            SettingKey::Appearance,
            ro_rights
        ),
        Appearance::Opaque as u8
    );

    set_value(
        &mut req,
        &mut resp,
        &mut store,
        SettingKey::HighContrast,
        1,
        rw_rights,
    );
    assert_eq!(
        get_value(
            &mut req,
            &mut resp,
            &mut store,
            SettingKey::HighContrast,
            ro_rights
        ),
        1
    );

    set_value(
        &mut req,
        &mut resp,
        &mut store,
        SettingKey::ReducedMotion,
        1,
        rw_rights,
    );
    assert_eq!(
        get_value(
            &mut req,
            &mut resp,
            &mut store,
            SettingKey::ReducedMotion,
            ro_rights
        ),
        1
    );

    let values_before_rejects = snapshot(&store);
    let roundtrip = values_before_rejects == [Appearance::Opaque as u8, 1, 1];
    assert!(roundtrip, "SETTINGS positive round-trip mismatch");

    // A syntactically valid Set must still be denied when the kernel resolves only READ.
    encode_set(
        &mut req,
        SettingKey::Appearance,
        Appearance::Light as u8,
        rw_rights,
    )
    .expect("SETTINGS RO-negative request encode failed");
    let ipc_ro_reject = matches!(
        handle_request(&req, &mut resp, ro_rights, &mut store),
        Err(SettingsError::AccessDenied)
    );
    assert!(
        ipc_ro_reject,
        "SETTINGS handler accepted Set with READ-only rights"
    );
    assert_eq!(
        snapshot(&store),
        values_before_rejects,
        "SETTINGS RO rejection partially mutated the store"
    );
    let ro_reject = cap_ro_reject && ipc_ro_reject;
    assert!(ro_reject);

    // Send malformed-but-well-framed wire payloads so validation runs in the handler.
    let invalid_values = [
        (SettingKey::Appearance as u16, 3u8),
        (SettingKey::HighContrast as u16, 2u8),
        (SettingKey::ReducedMotion as u16, 2u8),
    ];
    let mut bad_val_reject = true;
    for (raw_key, invalid_value) in invalid_values {
        let before = snapshot(&store);
        encode_raw_set(&mut req, raw_key, invalid_value);
        let rejected = matches!(
            handle_request(&req, &mut resp, rw_rights, &mut store),
            Err(SettingsError::InvalidValue)
        );
        assert!(
            rejected,
            "SETTINGS accepted invalid value for key {}",
            raw_key
        );
        assert_eq!(
            snapshot(&store),
            before,
            "SETTINGS invalid-value rejection partially mutated the store"
        );
        bad_val_reject &= rejected;
    }
    assert!(bad_val_reject);

    // Unknown key IDs fail closed for both Get and Set; neither operation may mutate state.
    let before_unknown = snapshot(&store);
    encode_raw_get(&mut req, 99);
    let unknown_get_reject = matches!(
        handle_request(&req, &mut resp, ro_rights, &mut store),
        Err(SettingsError::UnknownKey(99))
    );
    assert!(unknown_get_reject, "SETTINGS accepted unknown Get key");
    assert_eq!(snapshot(&store), before_unknown);

    encode_raw_set(&mut req, 99, 0);
    let unknown_set_reject = matches!(
        handle_request(&req, &mut resp, rw_rights, &mut store),
        Err(SettingsError::UnknownKey(99))
    );
    assert!(unknown_set_reject, "SETTINGS accepted unknown Set key");
    assert_eq!(snapshot(&store), before_unknown);
    let unknown_key_reject = unknown_get_reject && unknown_set_reject;
    assert!(unknown_key_reject);

    (
        snapshot(&store),
        roundtrip,
        ro_reject,
        bad_val_reject,
        unknown_key_reject,
    )
}
