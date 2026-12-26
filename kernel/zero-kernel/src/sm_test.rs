use cap::{CapError, CapTable, KernelObjectId, ObjectKind, Rights};
use sm::{
    LifecycleError, ServiceLifecycle, ServiceManifest, ServiceRegistry, ServiceState, SmError,
};


fn run_lifecycle_self_test() {
    let manifest = ServiceManifest::new("sm:health", 10, 50, 5, 2)
        .expect("SM lifecycle manifest construction failed");

    let dma_guard_rejected = matches!(
        ServiceLifecycle::new(manifest.with_requires_dma(true), false),
        Err(LifecycleError::DmaRequiresIommu)
    );
    assert!(dma_guard_rejected, "SM lifecycle DMA guard did not fail closed");

    let mut lifecycle =
        ServiceLifecycle::new(manifest, false).expect("SM lifecycle initialization failed");
    assert_eq!(lifecycle.state(), ServiceState::Registered);

    let generation_1 = lifecycle.begin_spawn().expect("SM lifecycle spawn failed");
    assert_eq!(lifecycle.state(), ServiceState::Spawning);
    lifecycle
        .mark_running(generation_1, 100)
        .expect("SM lifecycle initial running transition failed");
    assert_eq!(lifecycle.state(), ServiceState::Running);

    lifecycle
        .heartbeat(generation_1, 104)
        .expect("SM lifecycle heartbeat failed");
    let stale_rejected = matches!(
        lifecycle.heartbeat(0, 105),
        Err(LifecycleError::StaleGeneration {
            expected: 1,
            got: 0
        })
    );
    assert!(stale_rejected, "SM lifecycle accepted a stale generation");

    assert!(matches!(
        lifecycle.check_heartbeat_timeout(113),
        Err(LifecycleError::HeartbeatNotTimedOut {
            elapsed: 9,
            timeout: 10
        })
    ));
    lifecycle
        .check_heartbeat_timeout(114)
        .expect("SM lifecycle heartbeat timeout transition failed");
    assert_eq!(lifecycle.state(), ServiceState::Unresponsive);
    assert_eq!(lifecycle.crash_count(), 1);

    lifecycle
        .begin_revoke()
        .expect("SM lifecycle revoke transition failed");
    assert_eq!(
        lifecycle.finish_revoke(115),
        Ok(ServiceState::Backoff)
    );
    assert!(matches!(
        lifecycle.try_respawn(119),
        Err(LifecycleError::BackoffNotElapsed {
            elapsed: 4,
            required: 5
        })
    ));

    let generation_2 = lifecycle
        .try_respawn(120)
        .expect("SM lifecycle respawn after backoff failed");
    assert_eq!(generation_2, 2);
    lifecycle
        .mark_running(generation_2, 121)
        .expect("SM lifecycle second running transition failed");
    lifecycle
        .heartbeat(generation_2, 171)
        .expect("SM lifecycle healthy heartbeat failed");
    assert_eq!(lifecycle.state(), ServiceState::Running);
    assert!(lifecycle.is_healthy(171));
    assert_eq!(lifecycle.crash_count(), 0);

    crate::serial::print_line(
        "SM_LIFECYCLE: registered=ok spawn=ok running=ok heartbeat=ok stale_reject=true timeout=ok revoke=ok backoff_guard=true respawn=ok generation=2 healthy_reset=true dma_guard=true ok",
    );
}

pub fn run_sm_self_test() -> (usize, bool, bool) {
    let mut table = CapTable::<8>::new();
    let mut registry = ServiceRegistry::<4>::new();

    let admin = table
        .insert(
            KernelObjectId(1),
            ObjectKind::Process,
            Rights::READ.union(Rights::WRITE),
        )
        .expect("SM admin handle insert failed");
    let client = table
        .insert(KernelObjectId(2), ObjectKind::Process, Rights::READ)
        .expect("SM client handle insert failed");

    let _owner = registry
        .register_service(&mut table, admin, "sm:health", KernelObjectId(0x534D))
        .expect("SM register failed");

    let svc = registry
        .get_service(&mut table, client, "sm:health")
        .expect("SM lookup failed");
    let (obj, kind, rights) = table
        .resolve(svc, Rights::READ.union(Rights::WRITE))
        .expect("SM handle resolve failed");
    assert_eq!(obj, KernelObjectId(0x534D));
    assert_eq!(kind, ObjectKind::Service);
    assert!(!rights.contains(Rights::DUPLICATE));

    let dup_rejected = matches!(
        registry.register_service(&mut table, admin, "sm:health", KernelObjectId(0x534E)),
        Err(SmError::AlreadyRegistered)
    );
    assert!(dup_rejected);

    let auth_rejected = matches!(
        registry.register_service(&mut table, client, "sm:evil", KernelObjectId(0xBAD)),
        Err(SmError::Cap(CapError::AccessDenied))
    );
    assert!(auth_rejected);

    run_lifecycle_self_test();

    (registry.service_count(), dup_rejected, auth_rejected)
}
