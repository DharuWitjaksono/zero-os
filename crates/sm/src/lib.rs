#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use cap::{CapError, CapTable, Handle, KernelObjectId, ObjectKind, Rights};

pub mod lifecycle;
pub use lifecycle::{LifecycleError, ServiceLifecycle, ServiceManifest, ServiceState};

pub const MAX_SERVICE_NAME: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmError {
    EmptyName,
    NameTooLong,
    InvalidNameChar,
    RegistryFull,
    AlreadyRegistered,
    NotFound,
    InvalidObjectId,
    Cap(CapError),
}

impl From<CapError> for SmError {
    fn from(err: CapError) -> Self {
        Self::Cap(err)
    }
}

#[derive(Clone, Copy)]
struct ServiceEntry {
    occupied: bool,
    name: [u8; MAX_SERVICE_NAME],
    name_len: usize,
    object_id: KernelObjectId,
}

impl ServiceEntry {
    const fn empty() -> Self {
        Self {
            occupied: false,
            name: [0u8; MAX_SERVICE_NAME],
            name_len: 0,
            object_id: KernelObjectId(0),
        }
    }

    fn matches(&self, target: &[u8]) -> bool {
        self.occupied && self.name_len == target.len() && &self.name[..self.name_len] == target
    }
}

pub(crate) fn validate_name(name: &str) -> Result<&[u8], SmError> {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return Err(SmError::EmptyName);
    }
    if bytes.len() > MAX_SERVICE_NAME {
        return Err(SmError::NameTooLong);
    }
    for &b in bytes {
        let valid = b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'_' | b'-');
        if !valid {
            return Err(SmError::InvalidNameChar);
        }
    }
    Ok(bytes)
}

/// Fixed-capacity kernel Service Manager (`sm`) registry (no heap allocation).
/// Every operation enforces capability rights through `cap::CapTable`.
pub struct ServiceRegistry<const MAX_SERVICES: usize> {
    entries: [ServiceEntry; MAX_SERVICES],
    count: usize,
}

impl<const MAX_SERVICES: usize> Default for ServiceRegistry<MAX_SERVICES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const MAX_SERVICES: usize> ServiceRegistry<MAX_SERVICES> {
    pub const fn new() -> Self {
        Self {
            entries: [ServiceEntry::empty(); MAX_SERVICES],
            count: 0,
        }
    }

    pub const fn service_count(&self) -> usize {
        self.count
    }

    /// Register a named service and return its owner handle.
    ///
    /// # Verification Contract
    /// - `requires`: `caller` is a live handle in `table` with `Rights::WRITE`,
    ///   `name` is valid ASCII (`1..=MAX_SERVICE_NAME`), `service_obj.0 != 0`,
    ///   and `name` is not already registered.
    /// - `ensures`: stores the service entry, increments `service_count`, and
    ///   returns a `Service` handle with `READ | WRITE | DUPLICATE`.
    /// - `error`: returns `Cap(_)`, `EmptyName`, `NameTooLong`, `InvalidNameChar`,
    ///   `InvalidObjectId`, `AlreadyRegistered`, or `RegistryFull`.
    pub fn register_service<const MAX_HANDLES: usize>(
        &mut self,
        table: &mut CapTable<MAX_HANDLES>,
        caller: Handle,
        name: &str,
        service_obj: KernelObjectId,
    ) -> Result<Handle, SmError> {
        let (_, caller_kind, _) = table.resolve(caller, Rights::WRITE)?;
        if caller_kind != ObjectKind::Process {
            return Err(SmError::Cap(CapError::AccessDenied));
        }
        let name_bytes = validate_name(name)?;
        if service_obj.0 == 0 {
            return Err(SmError::InvalidObjectId);
        }
        if self.entries.iter().any(|e| e.matches(name_bytes)) {
            return Err(SmError::AlreadyRegistered);
        }
        let slot = self
            .entries
            .iter()
            .position(|e| !e.occupied)
            .ok_or(SmError::RegistryFull)?;

        let owner_rights = Rights::READ.union(Rights::WRITE).union(Rights::DUPLICATE);
        let handle = table.insert(service_obj, ObjectKind::Service, owner_rights)?;

        let mut stored = [0u8; MAX_SERVICE_NAME];
        stored[..name_bytes.len()].copy_from_slice(name_bytes);
        self.entries[slot] = ServiceEntry {
            occupied: true,
            name: stored,
            name_len: name_bytes.len(),
            object_id: service_obj,
        };
        self.count += 1;
        Ok(handle)
    }

    /// Look up a registered service by name and mint a least-privilege client handle.
    ///
    /// # Verification Contract
    /// - `requires`: `caller` is a live handle in `table` with `Rights::READ`,
    ///   and `name` is a valid registered service name.
    /// - `ensures`: inserts and returns a new `Service` handle with attenuated
    ///   `READ | WRITE` rights (no `DUPLICATE`).
    /// - `error`: returns `Cap(_)`, `EmptyName`, `NameTooLong`, `InvalidNameChar`,
    ///   or `NotFound`.
    pub fn get_service<const MAX_HANDLES: usize>(
        &self,
        table: &mut CapTable<MAX_HANDLES>,
        caller: Handle,
        name: &str,
    ) -> Result<Handle, SmError> {
        table.resolve(caller, Rights::READ)?;
        let name_bytes = validate_name(name)?;
        let entry = self
            .entries
            .iter()
            .find(|e| e.matches(name_bytes))
            .ok_or(SmError::NotFound)?;

        let client_rights = Rights::READ.union(Rights::WRITE);
        let handle = table.insert(entry.object_id, ObjectKind::Service, client_rights)?;
        Ok(handle)
    }

    /// Remove a registered service by name.
    ///
    /// # Verification Contract
    /// - `requires`: `caller` is a live handle in `table` with `Rights::WRITE`,
    ///   and `name` is currently registered.
    /// - `ensures`: clears the registry slot and decrements `service_count` by 1.
    /// - `error`: returns `Cap(_)`, `EmptyName`, `NameTooLong`, `InvalidNameChar`,
    ///   or `NotFound`.
    pub fn unregister_service<const MAX_HANDLES: usize>(
        &mut self,
        table: &CapTable<MAX_HANDLES>,
        caller: Handle,
        name: &str,
    ) -> Result<(), SmError> {
        let (_, caller_kind, _) = table.resolve(caller, Rights::WRITE)?;
        if caller_kind != ObjectKind::Process {
            return Err(SmError::Cap(CapError::AccessDenied));
        }
        let name_bytes = validate_name(name)?;
        let entry = self
            .entries
            .iter_mut()
            .find(|e| e.matches(name_bytes))
            .ok_or(SmError::NotFound)?;

        *entry = ServiceEntry::empty();
        self.count -= 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_get_and_unregister_lifecycle() {
        let mut table = CapTable::<8>::new();
        let mut sm = ServiceRegistry::<4>::new();
        let admin = table
            .insert(
                KernelObjectId(1),
                ObjectKind::Process,
                Rights::READ.union(Rights::WRITE),
            )
            .unwrap();
        let client = table
            .insert(KernelObjectId(2), ObjectKind::Process, Rights::READ)
            .unwrap();

        let owner_h = sm
            .register_service(&mut table, admin, "fs:root", KernelObjectId(100))
            .unwrap();
        assert_eq!(sm.service_count(), 1);
        assert_eq!(
            table.resolve(owner_h, Rights::DUPLICATE),
            Ok((
                KernelObjectId(100),
                ObjectKind::Service,
                Rights::READ.union(Rights::WRITE).union(Rights::DUPLICATE)
            ))
        );

        let svc_h = sm.get_service(&mut table, client, "fs:root").unwrap();
        assert_eq!(
            table.resolve(svc_h, Rights::READ.union(Rights::WRITE)),
            Ok((
                KernelObjectId(100),
                ObjectKind::Service,
                Rights::READ.union(Rights::WRITE)
            ))
        );
        // Client handle must be attenuated (cannot duplicate) and cannot unregister services.
        assert_eq!(
            table.resolve(svc_h, Rights::DUPLICATE),
            Err(CapError::AccessDenied)
        );
        assert_eq!(
            sm.unregister_service(&table, svc_h, "fs:root"),
            Err(SmError::Cap(CapError::AccessDenied))
        );
        assert_eq!(
            sm.register_service(&mut table, svc_h, "evil:svc", KernelObjectId(101)),
            Err(SmError::Cap(CapError::AccessDenied))
        );

        sm.unregister_service(&table, admin, "fs:root").unwrap();
        assert_eq!(sm.service_count(), 0);
        assert_eq!(
            sm.get_service(&mut table, client, "fs:root"),
            Err(SmError::NotFound)
        );
    }

    #[test]
    fn enforces_capability_rights_and_stale_handles() {
        let mut table = CapTable::<8>::new();
        let mut sm = ServiceRegistry::<2>::new();
        let ro = table
            .insert(KernelObjectId(1), ObjectKind::Process, Rights::READ)
            .unwrap();
        let wo = table
            .insert(KernelObjectId(2), ObjectKind::Process, Rights::WRITE)
            .unwrap();

        assert_eq!(
            sm.register_service(&mut table, ro, "net:tcp", KernelObjectId(50)),
            Err(SmError::Cap(CapError::AccessDenied))
        );
        sm.register_service(&mut table, wo, "net:tcp", KernelObjectId(50))
            .unwrap();
        assert_eq!(
            sm.get_service(&mut table, wo, "net:tcp"),
            Err(SmError::Cap(CapError::AccessDenied))
        );
        assert_eq!(
            sm.unregister_service(&table, ro, "net:tcp"),
            Err(SmError::Cap(CapError::AccessDenied))
        );

        table.close(ro).unwrap();
        assert_eq!(
            sm.get_service(&mut table, ro, "net:tcp"),
            Err(SmError::Cap(CapError::StaleHandle))
        );
    }

    #[test]
    fn rejects_invalid_names_duplicates_and_full_registry() {
        let mut table = CapTable::<8>::new();
        let mut sm = ServiceRegistry::<1>::new();
        let admin = table
            .insert(
                KernelObjectId(1),
                ObjectKind::Process,
                Rights::READ.union(Rights::WRITE),
            )
            .unwrap();

        assert_eq!(
            sm.register_service(&mut table, admin, "", KernelObjectId(10)),
            Err(SmError::EmptyName)
        );
        assert_eq!(
            sm.register_service(
                &mut table,
                admin,
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                KernelObjectId(10)
            ),
            Err(SmError::NameTooLong)
        );
        assert_eq!(
            sm.register_service(&mut table, admin, "bad name!", KernelObjectId(10)),
            Err(SmError::InvalidNameChar)
        );
        assert_eq!(
            sm.register_service(&mut table, admin, "ok:svc", KernelObjectId(0)),
            Err(SmError::InvalidObjectId)
        );

        sm.register_service(&mut table, admin, "ok:svc", KernelObjectId(10))
            .unwrap();
        assert_eq!(
            sm.register_service(&mut table, admin, "ok:svc", KernelObjectId(11)),
            Err(SmError::AlreadyRegistered)
        );
        assert_eq!(
            sm.register_service(&mut table, admin, "other:svc", KernelObjectId(12)),
            Err(SmError::RegistryFull)
        );
    }
}
