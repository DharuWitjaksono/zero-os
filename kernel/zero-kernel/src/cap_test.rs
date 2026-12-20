use cap::{CapError, CapTable, KernelObjectId, ObjectKind, Rights};

pub fn run_cap_self_test() -> usize {
    let mut table = CapTable::<8>::new();
    let rwd = Rights::READ.union(Rights::WRITE).union(Rights::DUPLICATE);
    let h = table
        .insert(KernelObjectId(1), ObjectKind::Channel, rwd)
        .expect("CAP insert failed");

    let (oid, kind, _) = table
        .resolve(h, Rights::READ.union(Rights::WRITE))
        .expect("CAP resolve failed");
    assert_eq!(oid, KernelObjectId(1));
    assert_eq!(kind, ObjectKind::Channel);

    let ro = table
        .duplicate(h, Rights::READ)
        .expect("CAP attenuate duplicate failed");
    assert_eq!(
        table.resolve(ro, Rights::WRITE),
        Err(CapError::AccessDenied)
    );
    assert_eq!(
        table.duplicate(h, rwd.union(Rights::TRANSFER)),
        Err(CapError::RightsAmplification)
    );

    table.close(h).expect("CAP close original failed");
    assert_eq!(table.resolve(h, Rights::READ), Err(CapError::StaleHandle));
    table.close(ro).expect("CAP close duplicate failed");
    assert_eq!(table.live_count(), 0);
    table.live_count()
}
