#![no_std]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapError {
    InvalidObjectId,
    InvalidRightsMask,
    TableFull,
    InvalidHandle,
    StaleHandle,
    AccessDenied,
    RightsAmplification,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    Channel = 1,
    Port = 2,
    Event = 3,
    Vmo = 4,
    Process = 5,
    Thread = 6,
    Service = 7,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KernelObjectId(pub u64);

/// Bitmask capability rights inspired by Horizon OS / Zircon Object-Handle-Rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights(u32);

impl Rights {
    pub const NONE: Self = Self(0);
    pub const READ: Self = Self(1 << 0);
    pub const WRITE: Self = Self(1 << 1);
    pub const DUPLICATE: Self = Self(1 << 2);
    pub const TRANSFER: Self = Self(1 << 3);
    pub const SIGNAL: Self = Self(1 << 4);
    pub const WAIT: Self = Self(1 << 5);
    pub const ALL: Self = Self(
        Self::READ.0
            | Self::WRITE.0
            | Self::DUPLICATE.0
            | Self::TRANSFER.0
            | Self::SIGNAL.0
            | Self::WAIT.0,
    );

    pub const fn from_bits(bits: u32) -> Result<Self, CapError> {
        if (bits & !Self::ALL.0) != 0 {
            return Err(CapError::InvalidRightsMask);
        }
        Ok(Self(bits))
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub const fn contains(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }

    pub const fn is_subset_of(self, superset: Self) -> bool {
        (self.0 & !superset.0) == 0
    }

    pub const fn is_valid(self) -> bool {
        (self.0 & !Self::ALL.0) == 0
    }
}

/// Generational opaque handle packed as `(generation << 16) | slot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle(u32);

impl Handle {
    pub const fn new(slot: u16, generation: u16) -> Self {
        Self(((generation as u32) << 16) | (slot as u32))
    }

    pub const fn slot(self) -> usize {
        (self.0 & 0xFFFF) as usize
    }

    pub const fn generation(self) -> u16 {
        (self.0 >> 16) as u16
    }

    pub const fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy)]
struct HandleEntry {
    occupied: bool,
    retired: bool,
    generation: u16,
    object_id: KernelObjectId,
    kind: ObjectKind,
    rights: Rights,
}

impl HandleEntry {
    const fn empty() -> Self {
        Self {
            occupied: false,
            retired: false,
            generation: 1,
            object_id: KernelObjectId(0),
            kind: ObjectKind::Channel,
            rights: Rights::NONE,
        }
    }
}

/// Fixed-capacity kernel handle table (no heap allocation).
pub struct CapTable<const MAX_HANDLES: usize> {
    entries: [HandleEntry; MAX_HANDLES],
    live: usize,
}

impl<const MAX_HANDLES: usize> Default for CapTable<MAX_HANDLES> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const MAX_HANDLES: usize> CapTable<MAX_HANDLES> {
    pub const fn new() -> Self {
        Self {
            entries: [HandleEntry::empty(); MAX_HANDLES],
            live: 0,
        }
    }

    pub const fn live_count(&self) -> usize {
        self.live
    }

    /// Insert a new handle pointing to `(object_id, kind)` with `rights`.
    ///
    /// # Verification Contract
    /// - `requires`: `object_id.0 != 0`, `rights.is_valid()`, and at least one free slot exists.
    /// - `ensures`: stores entry with active generation (`>= 1`), increments `live_count`,
    ///   and returns a handle resolving to the inserted object and rights.
    /// - `error`: returns `InvalidObjectId`, `InvalidRightsMask`, or `TableFull`.
    pub fn insert(
        &mut self,
        object_id: KernelObjectId,
        kind: ObjectKind,
        rights: Rights,
    ) -> Result<Handle, CapError> {
        if object_id.0 == 0 {
            return Err(CapError::InvalidObjectId);
        }
        if !rights.is_valid() {
            return Err(CapError::InvalidRightsMask);
        }
        let slot = self
            .entries
            .iter()
            .position(|e| !e.occupied && !e.retired)
            .ok_or(CapError::TableFull)?;
        if slot > u16::MAX as usize {
            return Err(CapError::TableFull);
        }
        let generation = self.entries[slot].generation;
        self.entries[slot] = HandleEntry {
            occupied: true,
            retired: false,
            generation,
            object_id,
            kind,
            rights,
        };
        self.live += 1;
        Ok(Handle::new(slot as u16, generation))
    }

    fn get_live(&self, handle: Handle) -> Result<&HandleEntry, CapError> {
        let entry = self
            .entries
            .get(handle.slot())
            .ok_or(CapError::InvalidHandle)?;
        if !entry.occupied || entry.generation != handle.generation() {
            return Err(CapError::StaleHandle);
        }
        Ok(entry)
    }

    /// Resolve a handle and assert that it carries all `required` rights.
    ///
    /// # Verification Contract
    /// - `requires`: `handle` is live with matching generation and holds `required`.
    /// - `ensures`: returns `(object_id, kind, rights)` without mutating table state.
    /// - `error`: returns `InvalidHandle`, `StaleHandle`, or `AccessDenied`.
    pub fn resolve(
        &self,
        handle: Handle,
        required: Rights,
    ) -> Result<(KernelObjectId, ObjectKind, Rights), CapError> {
        let entry = self.get_live(handle)?;
        if !entry.rights.contains(required) {
            return Err(CapError::AccessDenied);
        }
        Ok((entry.object_id, entry.kind, entry.rights))
    }

    /// Duplicate a handle with equal or strictly attenuated rights.
    ///
    /// # Verification Contract
    /// - `requires`: source handle is live with `Rights::DUPLICATE`, `new_rights.is_valid()`,
    ///   and `new_rights.is_subset_of(source_rights)`.
    /// - `ensures`: allocates a new handle referencing the same `(object_id, kind)` with
    ///   `new_rights` (rights amplification is impossible).
    /// - `error`: `InvalidHandle`, `StaleHandle`, `AccessDenied`, `InvalidRightsMask`,
    ///   `RightsAmplification`, or `TableFull`.
    pub fn duplicate(&mut self, handle: Handle, new_rights: Rights) -> Result<Handle, CapError> {
        if !new_rights.is_valid() {
            return Err(CapError::InvalidRightsMask);
        }
        let (object_id, kind, src_rights) = {
            let entry = self.get_live(handle)?;
            (entry.object_id, entry.kind, entry.rights)
        };
        if !src_rights.contains(Rights::DUPLICATE) {
            return Err(CapError::AccessDenied);
        }
        if !new_rights.is_subset_of(src_rights) {
            return Err(CapError::RightsAmplification);
        }
        self.insert(object_id, kind, new_rights)
    }

    /// Close a live handle and bump its slot generation so old copies become stale.
    ///
    /// # Verification Contract
    /// - `requires`: `handle` is live with matching generation.
    /// - `ensures`: slot is marked empty, generation advances or the exhausted slot is retired, and
    ///   `live_count` decrements by 1.
    /// - `error`: returns `InvalidHandle` or `StaleHandle`.
    pub fn close(&mut self, handle: Handle) -> Result<(), CapError> {
        let entry = self
            .entries
            .get_mut(handle.slot())
            .ok_or(CapError::InvalidHandle)?;
        if !entry.occupied || entry.generation != handle.generation() {
            return Err(CapError::StaleHandle);
        }
        entry.occupied = false;
        if entry.generation == u16::MAX {
            entry.retired = true;
        } else {
            entry.generation += 1;
        }
        self.live -= 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_resolve_and_close_rejects_stale_handle() {
        let mut table = CapTable::<4>::new();
        let rw = Rights::READ.union(Rights::WRITE);
        let h = table
            .insert(KernelObjectId(42), ObjectKind::Channel, rw)
            .unwrap();
        assert_eq!(table.live_count(), 1);
        assert_eq!(
            table.resolve(h, Rights::READ),
            Ok((KernelObjectId(42), ObjectKind::Channel, rw))
        );
        assert_eq!(
            table.resolve(h, Rights::SIGNAL),
            Err(CapError::AccessDenied)
        );

        table.close(h).unwrap();
        assert_eq!(table.live_count(), 0);
        assert_eq!(table.resolve(h, Rights::READ), Err(CapError::StaleHandle));
        assert_eq!(table.close(h), Err(CapError::StaleHandle));

        // Reusing the same slot must yield a new generation so the old handle stays stale.
        let h2 = table
            .insert(KernelObjectId(99), ObjectKind::Event, Rights::SIGNAL)
            .unwrap();
        assert_eq!(h2.slot(), h.slot());
        assert_ne!(h2.generation(), h.generation());
        assert_eq!(table.resolve(h, Rights::READ), Err(CapError::StaleHandle));
        assert_eq!(
            table.resolve(h2, Rights::SIGNAL),
            Ok((KernelObjectId(99), ObjectKind::Event, Rights::SIGNAL))
        );
    }

    #[test]
    fn duplicate_enforces_rights_attenuation() {
        let mut table = CapTable::<4>::new();
        let rwd = Rights::READ.union(Rights::WRITE).union(Rights::DUPLICATE);
        let h = table
            .insert(KernelObjectId(7), ObjectKind::Vmo, rwd)
            .unwrap();

        let ro = table.duplicate(h, Rights::READ).unwrap();
        assert_eq!(table.live_count(), 2);
        assert_eq!(
            table.resolve(ro, Rights::READ),
            Ok((KernelObjectId(7), ObjectKind::Vmo, Rights::READ))
        );
        assert_eq!(
            table.resolve(ro, Rights::WRITE),
            Err(CapError::AccessDenied)
        );
        assert_eq!(
            table.duplicate(ro, Rights::READ),
            Err(CapError::AccessDenied)
        );
        assert_eq!(
            table.duplicate(h, rwd.union(Rights::TRANSFER)),
            Err(CapError::RightsAmplification)
        );
    }

    #[test]
    fn rejects_invalid_object_id_unknown_rights_and_table_full() {
        let mut table = CapTable::<1>::new();
        assert_eq!(
            table.insert(KernelObjectId(0), ObjectKind::Channel, Rights::READ),
            Err(CapError::InvalidObjectId)
        );
        assert_eq!(Rights::from_bits(1 << 31), Err(CapError::InvalidRightsMask));
        let _ = table
            .insert(KernelObjectId(1), ObjectKind::Service, Rights::READ)
            .unwrap();
        assert_eq!(
            table.insert(KernelObjectId(2), ObjectKind::Service, Rights::READ),
            Err(CapError::TableFull)
        );
        assert_eq!(
            table.resolve(Handle::new(5, 1), Rights::READ),
            Err(CapError::InvalidHandle)
        );
    }

    #[test]
    fn exhausted_generation_retires_slot_instead_of_reviving_old_handles() {
        let mut table = CapTable::<1>::new();
        table.entries[0].generation = u16::MAX;
        let last = table
            .insert(KernelObjectId(9), ObjectKind::Event, Rights::READ)
            .unwrap();
        assert_eq!(last.generation(), u16::MAX);
        table.close(last).unwrap();
        assert_eq!(
            table.resolve(last, Rights::READ),
            Err(CapError::StaleHandle)
        );
        assert_eq!(
            table.insert(KernelObjectId(10), ObjectKind::Event, Rights::READ),
            Err(CapError::TableFull)
        );
    }
}
