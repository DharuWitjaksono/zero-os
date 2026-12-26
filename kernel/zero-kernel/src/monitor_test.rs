use hipc::TlsIpcBuffer;
use zero_monitor::{
    decode_service_count_response, decode_snapshot_response, encode_query, handle_query,
    MonitorCmd, MonitorError, MonitorSnapshot, Rights,
};

pub fn run_monitor_self_test(
    cpus_online: u32,
    cpus_madt: u32,
    service_count: u32,
    pmm_usable_pages: u64,
    pmm_free_pages: u64,
    uptime_ticks: u64,
    irq_count: u64,
) -> (u8, bool) {
    let snap = MonitorSnapshot::new(
        cpus_online,
        cpus_madt,
        service_count,
        pmm_usable_pages,
        pmm_free_pages,
        uptime_ticks,
        irq_count,
    );

    let mut req = TlsIpcBuffer::new();
    let mut resp = TlsIpcBuffer::new();

    encode_query(&mut req, MonitorCmd::GetSnapshot, Rights::READ)
        .expect("MONITOR GetSnapshot encode failed");
    handle_query(&req, &mut resp, Rights::READ, &snap).expect("MONITOR GetSnapshot handle failed");
    let decoded = decode_snapshot_response(&resp).expect("MONITOR GetSnapshot decode failed");
    assert_eq!(decoded, snap);

    encode_query(&mut req, MonitorCmd::GetServiceCount, Rights::READ)
        .expect("MONITOR GetServiceCount encode failed");
    handle_query(&req, &mut resp, Rights::READ, &snap)
        .expect("MONITOR GetServiceCount handle failed");
    let svc = decode_service_count_response(&resp).expect("MONITOR GetServiceCount decode failed");
    assert_eq!(svc, service_count);

    let ro_rejected = matches!(
        encode_query(&mut req, MonitorCmd::GetSnapshot, Rights::WRITE),
        Err(MonitorError::AccessDenied)
    );
    assert!(ro_rejected);

    (decoded.pmm_used_percent(), ro_rejected)
}
