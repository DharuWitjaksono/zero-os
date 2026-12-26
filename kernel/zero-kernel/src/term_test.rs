use cap::{CapError, CapTable, KernelObjectId, ObjectKind};
use hipc::TlsIpcBuffer;
use zero_term::{
    decode_reply, encode_request, handle_request, AbiError, Rights, TermCmd, TermError, TermState,
    TermStatus, TERM_REQUIRED_RIGHTS,
};

pub fn run_term_self_test() -> (usize, bool, bool) {
    // Derive caller_rights exclusively from the kernel capability table (never from IPC payload).
    let mut caps: CapTable<4> = CapTable::new();
    let rw_handle = caps
        .insert(
            KernelObjectId(0x7101),
            ObjectKind::Channel,
            TERM_REQUIRED_RIGHTS,
        )
        .expect("TERM rw cap insert failed");
    let ro_handle = caps
        .insert(KernelObjectId(0x7102), ObjectKind::Channel, Rights::READ)
        .expect("TERM ro cap insert failed");

    let (_, _, rw_rights) = caps
        .resolve(rw_handle, TERM_REQUIRED_RIGHTS)
        .expect("TERM rw cap resolve failed");
    let (_, _, ro_rights) = caps
        .resolve(ro_handle, Rights::READ)
        .expect("TERM ro cap resolve failed");
    let cap_ro_denied = matches!(
        caps.resolve(ro_handle, TERM_REQUIRED_RIGHTS),
        Err(CapError::AccessDenied)
    );
    assert!(cap_ro_denied);

    let mut state = TermState::new();
    let mut req = TlsIpcBuffer::new();
    let mut resp = TlsIpcBuffer::new();

    encode_request(&mut req, TermCmd::SubmitLine, b"echo ok", rw_rights)
        .expect("TERM echo encode failed");
    handle_request(&req, &mut resp, rw_rights, &mut state).expect("TERM echo handle failed");
    let (reply, out) = decode_reply(&resp, TermCmd::SubmitLine).expect("TERM echo decode failed");
    assert_eq!(reply.status, TermStatus::Ok as u32);
    assert_eq!(out, b"ok");
    assert_eq!(state.line_count(), 1);

    let ipc_ro_denied = matches!(
        handle_request(&req, &mut resp, ro_rights, &mut state),
        Err(TermError::AccessDenied)
    );
    assert!(ipc_ro_denied);

    // Verify control chars (\x1b, \r, \0) fail closed so serial/framebuffer cannot be corrupted.
    let esc_rejected = matches!(
        encode_request(&mut req, TermCmd::SubmitLine, b"a\x1bb", rw_rights),
        Err(TermError::Abi(AbiError::InvalidValue))
    );
    let cr_rejected = matches!(
        encode_request(&mut req, TermCmd::SubmitLine, b"a\rb", rw_rights),
        Err(TermError::Abi(AbiError::InvalidValue))
    );
    let nul_rejected = matches!(
        encode_request(&mut req, TermCmd::SubmitLine, b"a\0b", rw_rights),
        Err(TermError::Abi(AbiError::InvalidValue))
    );
    let ctrl_rejected = esc_rejected && cr_rejected && nul_rejected;
    assert!(ctrl_rejected);

    (
        state.line_count(),
        cap_ro_denied && ipc_ro_denied,
        ctrl_rejected,
    )
}
