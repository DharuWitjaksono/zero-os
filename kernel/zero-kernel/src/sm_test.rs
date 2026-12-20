use cap::{CapError, CapTable, KernelObjectId, ObjectKind, Rights};
use sm::{ServiceRegistry, SmError};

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

    (registry.service_count(), dup_rejected, auth_rejected)
}
