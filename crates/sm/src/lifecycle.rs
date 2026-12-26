//! Service Manager (`sm`) lifecycle state machine and fail-closed manifest (Stage 7b).
//!
//! Pure `no_std`, zero `unsafe`, explicit transitions, bounded anti-crash-loop
//! restart policy, `generation: u32` anti-stale-handle guard, saturating tick math,
//! and fail-closed `requires_dma` guard while IOMMU is inactive.

use crate::{validate_name, SmError, MAX_SERVICE_NAME};

/// Explicit lifecycle states for a managed service instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Registered,
    Spawning,
    Running,
    Unresponsive,
    Crashed,
    Revoking,
    Backoff,
    Failed,
}

/// Errors returned by manifest validation or lifecycle state transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleError {
    InvalidName(SmError),
    ZeroHeartbeatTimeout,
    ZeroHealthyUptime,
    DmaRequiresIommu,
    InvalidTransition {
        from: ServiceState,
        to: ServiceState,
    },
    StaleGeneration {
        expected: u32,
        got: u32,
    },
    BackoffNotElapsed {
        elapsed: u64,
        required: u64,
    },
    HeartbeatNotTimedOut {
        elapsed: u64,
        timeout: u64,
    },
    GenerationExhausted,
}

/// Fixed-size, heap-free manifest defining a managed service's supervision contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceManifest {
    name: [u8; MAX_SERVICE_NAME],
    name_len: usize,
    pub heartbeat_timeout_ticks: u64,
    pub healthy_uptime_ticks: u64,
    pub backoff_ticks: u64,
    pub max_restarts: u32,
    pub requires_dma: bool,
}

impl ServiceManifest {
    /// Construct a manifest with `requires_dma = false` (default safe policy).
    pub fn new(
        name: &str,
        heartbeat_timeout_ticks: u64,
        healthy_uptime_ticks: u64,
        backoff_ticks: u64,
        max_restarts: u32,
    ) -> Result<Self, LifecycleError> {
        let name_bytes = validate_name(name).map_err(LifecycleError::InvalidName)?;
        let mut stored = [0u8; MAX_SERVICE_NAME];
        stored[..name_bytes.len()].copy_from_slice(name_bytes);
        let manifest = Self {
            name: stored,
            name_len: name_bytes.len(),
            heartbeat_timeout_ticks,
            healthy_uptime_ticks,
            backoff_ticks,
            max_restarts,
            requires_dma: false,
        };
        manifest.validate(false)?;
        Ok(manifest)
    }

    /// Set the `requires_dma` flag explicitly (still gated fail-closed by `validate(iommu_active)`).
    pub const fn with_requires_dma(mut self, requires_dma: bool) -> Self {
        self.requires_dma = requires_dma;
        self
    }

    /// Borrow validated ASCII service name bytes.
    pub fn name_bytes(&self) -> &[u8] {
        &self.name[..self.name_len]
    }

    /// Fail-closed validation of manifest bounds and IOMMU DMA policy.
    pub fn validate(&self, iommu_active: bool) -> Result<(), LifecycleError> {
        if self.name_len == 0 || self.name_len > MAX_SERVICE_NAME {
            return Err(LifecycleError::InvalidName(SmError::EmptyName));
        }
        if self.heartbeat_timeout_ticks == 0 {
            return Err(LifecycleError::ZeroHeartbeatTimeout);
        }
        if self.healthy_uptime_ticks == 0 {
            return Err(LifecycleError::ZeroHealthyUptime);
        }
        if self.requires_dma && !iommu_active {
            return Err(LifecycleError::DmaRequiresIommu);
        }
        Ok(())
    }
}

/// Fail-closed supervisor state machine for a single managed service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceLifecycle {
    manifest: ServiceManifest,
    state: ServiceState,
    generation: u32,
    crash_count: u32,
    started_tick: u64,
    last_heartbeat_tick: u64,
    backoff_started_tick: u64,
}

impl ServiceLifecycle {
    /// Create a new lifecycle controller in `ServiceState::Registered` at `generation = 1`.
    pub fn new(manifest: ServiceManifest, iommu_active: bool) -> Result<Self, LifecycleError> {
        manifest.validate(iommu_active)?;
        Ok(Self {
            manifest,
            state: ServiceState::Registered,
            generation: 1,
            crash_count: 0,
            started_tick: 0,
            last_heartbeat_tick: 0,
            backoff_started_tick: 0,
        })
    }

    pub const fn manifest(&self) -> &ServiceManifest {
        &self.manifest
    }

    pub const fn state(&self) -> ServiceState {
        self.state
    }

    pub const fn generation(&self) -> u32 {
        self.generation
    }

    pub const fn crash_count(&self) -> u32 {
        self.crash_count
    }

    pub const fn started_tick(&self) -> u64 {
        self.started_tick
    }

    pub const fn last_heartbeat_tick(&self) -> u64 {
        self.last_heartbeat_tick
    }

    /// True if the service is `Running` and has stayed alive for at least `healthy_uptime_ticks`.
    pub const fn is_healthy(&self, now_tick: u64) -> bool {
        matches!(self.state, ServiceState::Running)
            && now_tick.saturating_sub(self.started_tick) >= self.manifest.healthy_uptime_ticks
    }

    fn check_generation(&self, got: u32) -> Result<(), LifecycleError> {
        if got == self.generation {
            Ok(())
        } else {
            Err(LifecycleError::StaleGeneration {
                expected: self.generation,
                got,
            })
        }
    }

    /// Transition `Registered -> Spawning` for initial launch.
    pub fn begin_spawn(&mut self) -> Result<u32, LifecycleError> {
        if self.state != ServiceState::Registered {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Spawning,
            });
        }
        self.state = ServiceState::Spawning;
        Ok(self.generation)
    }

    /// Transition `Spawning -> Running` for the active `generation`.
    pub fn mark_running(&mut self, generation: u32, now_tick: u64) -> Result<(), LifecycleError> {
        if self.state != ServiceState::Spawning {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Running,
            });
        }
        self.check_generation(generation)?;
        self.state = ServiceState::Running;
        self.started_tick = now_tick;
        self.last_heartbeat_tick = now_tick;
        Ok(())
    }

    /// Record a heartbeat from the active `generation`.
    /// Resets `crash_count` to `0` once uptime reaches `healthy_uptime_ticks`.
    pub fn heartbeat(&mut self, generation: u32, now_tick: u64) -> Result<(), LifecycleError> {
        if self.state != ServiceState::Running {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Running,
            });
        }
        self.check_generation(generation)?;
        self.last_heartbeat_tick = now_tick;
        if now_tick.saturating_sub(self.started_tick) >= self.manifest.healthy_uptime_ticks {
            self.crash_count = 0;
        }
        Ok(())
    }

    /// Evaluate heartbeat timeout using saturating tick subtraction.
    /// Transitions `Running -> Unresponsive` when elapsed `>= heartbeat_timeout_ticks`.
    pub fn check_heartbeat_timeout(&mut self, now_tick: u64) -> Result<(), LifecycleError> {
        if self.state != ServiceState::Running {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Unresponsive,
            });
        }
        let elapsed = now_tick.saturating_sub(self.last_heartbeat_tick);
        if elapsed < self.manifest.heartbeat_timeout_ticks {
            return Err(LifecycleError::HeartbeatNotTimedOut {
                elapsed,
                timeout: self.manifest.heartbeat_timeout_ticks,
            });
        }
        if now_tick.saturating_sub(self.started_tick) >= self.manifest.healthy_uptime_ticks {
            self.crash_count = 0;
        }
        self.crash_count = self.crash_count.saturating_add(1);
        self.state = ServiceState::Unresponsive;
        Ok(())
    }

    /// Transition `(Spawning | Running) -> Crashed` for the active `generation`.
    /// Resets `crash_count` before incrementing only if the service was `Running`
    /// past `healthy_uptime_ticks`.
    pub fn report_crash(&mut self, generation: u32, now_tick: u64) -> Result<(), LifecycleError> {
        if !matches!(self.state, ServiceState::Spawning | ServiceState::Running) {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Crashed,
            });
        }
        self.check_generation(generation)?;
        if self.state == ServiceState::Running
            && now_tick.saturating_sub(self.started_tick) >= self.manifest.healthy_uptime_ticks
        {
            self.crash_count = 0;
        }
        self.crash_count = self.crash_count.saturating_add(1);
        self.state = ServiceState::Crashed;
        Ok(())
    }

    /// Transition `(Unresponsive | Crashed) -> Revoking`.
    pub fn begin_revoke(&mut self) -> Result<(), LifecycleError> {
        if !matches!(
            self.state,
            ServiceState::Unresponsive | ServiceState::Crashed
        ) {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Revoking,
            });
        }
        self.state = ServiceState::Revoking;
        Ok(())
    }

    /// Complete revocation: transition to `Failed` when `crash_count > max_restarts`,
    /// otherwise transition to `Backoff` starting at `now_tick`.
    pub fn finish_revoke(&mut self, now_tick: u64) -> Result<ServiceState, LifecycleError> {
        if self.state != ServiceState::Revoking {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Backoff,
            });
        }
        if self.crash_count > self.manifest.max_restarts {
            self.state = ServiceState::Failed;
        } else {
            self.backoff_started_tick = now_tick;
            self.state = ServiceState::Backoff;
        }
        Ok(self.state)
    }

    /// Transition `Backoff -> Spawning` once `backoff_ticks` has elapsed,
    /// incrementing `generation` via `checked_add(1)`.
    /// Fails closed to terminal `Failed` on generation exhaustion.
    pub fn try_respawn(&mut self, now_tick: u64) -> Result<u32, LifecycleError> {
        if self.state != ServiceState::Backoff {
            return Err(LifecycleError::InvalidTransition {
                from: self.state,
                to: ServiceState::Spawning,
            });
        }
        let elapsed = now_tick.saturating_sub(self.backoff_started_tick);
        if elapsed < self.manifest.backoff_ticks {
            return Err(LifecycleError::BackoffNotElapsed {
                elapsed,
                required: self.manifest.backoff_ticks,
            });
        }
        match self.generation.checked_add(1) {
            Some(next_gen) => {
                self.generation = next_gen;
                self.state = ServiceState::Spawning;
                Ok(next_gen)
            }
            None => {
                self.state = ServiceState::Failed;
                Err(LifecycleError::GenerationExhausted)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> ServiceManifest {
        ServiceManifest::new("sm:echo", 10, 50, 5, 2).unwrap()
    }

    #[test]
    fn happy_path_registered_to_healthy_running() {
        let mut lc = ServiceLifecycle::new(sample_manifest(), false).unwrap();
        assert_eq!(lc.state(), ServiceState::Registered);
        assert_eq!(lc.generation(), 1);
        assert!(!lc.is_healthy(0));

        let g = lc.begin_spawn().unwrap();
        assert_eq!(g, 1);
        assert_eq!(lc.state(), ServiceState::Spawning);

        lc.mark_running(g, 100).unwrap();
        assert_eq!(lc.state(), ServiceState::Running);
        assert!(!lc.is_healthy(149));

        lc.heartbeat(g, 105).unwrap();
        assert_eq!(lc.last_heartbeat_tick(), 105);
        assert!(!lc.is_healthy(149));

        lc.heartbeat(g, 150).unwrap();
        assert!(lc.is_healthy(150));
        assert_eq!(lc.crash_count(), 0);
    }

    #[test]
    fn heartbeat_timeout_revokes_backs_off_and_respawns_new_generation() {
        let mut lc = ServiceLifecycle::new(sample_manifest(), false).unwrap();
        let g1 = lc.begin_spawn().unwrap();
        lc.mark_running(g1, 100).unwrap();

        // Below timeout -> stays Running.
        assert_eq!(
            lc.check_heartbeat_timeout(109),
            Err(LifecycleError::HeartbeatNotTimedOut {
                elapsed: 9,
                timeout: 10
            })
        );
        assert_eq!(lc.state(), ServiceState::Running);

        // Underflow-safe tick (now < last_heartbeat_tick) -> elapsed 0, no panic.
        assert_eq!(
            lc.check_heartbeat_timeout(50),
            Err(LifecycleError::HeartbeatNotTimedOut {
                elapsed: 0,
                timeout: 10
            })
        );

        // Hit timeout -> Unresponsive -> Revoking -> Backoff -> Spawning (gen 2).
        lc.check_heartbeat_timeout(110).unwrap();
        assert_eq!(lc.state(), ServiceState::Unresponsive);
        assert_eq!(lc.crash_count(), 1);

        lc.begin_revoke().unwrap();
        assert_eq!(lc.state(), ServiceState::Revoking);
        assert_eq!(lc.finish_revoke(112), Ok(ServiceState::Backoff));

        assert_eq!(
            lc.try_respawn(116),
            Err(LifecycleError::BackoffNotElapsed {
                elapsed: 4,
                required: 5
            })
        );
        let g2 = lc.try_respawn(117).unwrap();
        assert_eq!(g2, 2);
        assert_eq!(lc.state(), ServiceState::Spawning);
        lc.mark_running(g2, 120).unwrap();
        assert_eq!(lc.state(), ServiceState::Running);
    }

    #[test]
    fn stale_generation_rejected_on_heartbeat_and_crash() {
        let mut lc = ServiceLifecycle::new(sample_manifest(), false).unwrap();
        let g1 = lc.begin_spawn().unwrap();
        lc.mark_running(g1, 10).unwrap();
        lc.report_crash(g1, 20).unwrap();
        lc.begin_revoke().unwrap();
        lc.finish_revoke(20).unwrap();
        let g2 = lc.try_respawn(25).unwrap();
        assert_eq!(g2, 2);

        // Stale gen 1 cannot mark_running, heartbeat, or crash gen 2.
        assert_eq!(
            lc.mark_running(g1, 26),
            Err(LifecycleError::StaleGeneration {
                expected: 2,
                got: 1
            })
        );
        lc.mark_running(g2, 26).unwrap();
        assert_eq!(
            lc.heartbeat(g1, 30),
            Err(LifecycleError::StaleGeneration {
                expected: 2,
                got: 1
            })
        );
        assert_eq!(
            lc.report_crash(g1, 30),
            Err(LifecycleError::StaleGeneration {
                expected: 2,
                got: 1
            })
        );
        assert_eq!(lc.state(), ServiceState::Running);
        assert_eq!(lc.last_heartbeat_tick(), 26);
    }

    #[test]
    fn crash_loop_exceeding_max_restarts_enters_terminal_failed() {
        let mut lc = ServiceLifecycle::new(sample_manifest(), false).unwrap();
        // max_restarts = 2 -> crashes 1 and 2 respawn, crash 3 terminates in Failed.
        for cycle in 1..=2u32 {
            let g = if cycle == 1 {
                lc.begin_spawn().unwrap()
            } else {
                lc.try_respawn(cycle as u64 * 100).unwrap()
            };
            lc.mark_running(g, cycle as u64 * 100 + 1).unwrap();
            lc.report_crash(g, cycle as u64 * 100 + 2).unwrap();
            lc.begin_revoke().unwrap();
            assert_eq!(
                lc.finish_revoke(cycle as u64 * 100 + 3),
                Ok(ServiceState::Backoff)
            );
            assert_eq!(lc.crash_count(), cycle);
        }

        let g3 = lc.try_respawn(300).unwrap();
        lc.mark_running(g3, 301).unwrap();
        lc.report_crash(g3, 302).unwrap();
        lc.begin_revoke().unwrap();
        assert_eq!(lc.finish_revoke(303), Ok(ServiceState::Failed));
        assert_eq!(lc.state(), ServiceState::Failed);
        assert_eq!(lc.crash_count(), 3);

        // Terminal Failed rejects any further respawn or transition.
        assert_eq!(
            lc.try_respawn(9999),
            Err(LifecycleError::InvalidTransition {
                from: ServiceState::Failed,
                to: ServiceState::Spawning
            })
        );
        assert_eq!(
            lc.begin_spawn(),
            Err(LifecycleError::InvalidTransition {
                from: ServiceState::Failed,
                to: ServiceState::Spawning
            })
        );
    }

    #[test]
    fn crash_count_resets_only_after_healthy_uptime_window() {
        let mut lc = ServiceLifecycle::new(sample_manifest(), false).unwrap();
        // First crash before healthy_uptime_ticks (50).
        let g1 = lc.begin_spawn().unwrap();
        lc.mark_running(g1, 100).unwrap();
        lc.report_crash(g1, 120).unwrap();
        assert_eq!(lc.crash_count(), 1);
        lc.begin_revoke().unwrap();
        lc.finish_revoke(120).unwrap();

        // Respawn and run stably past healthy_uptime_ticks (125 + 50 = 175).
        let g2 = lc.try_respawn(125).unwrap();
        lc.mark_running(g2, 125).unwrap();
        lc.heartbeat(g2, 174).unwrap();
        assert_eq!(lc.crash_count(), 1); // still 1 at uptime 49
        lc.heartbeat(g2, 175).unwrap();
        assert_eq!(lc.crash_count(), 0); // reset at uptime 50
    }

    #[test]
    fn manifest_validation_and_iommu_dma_guard_fail_closed() {
        assert_eq!(
            ServiceManifest::new("", 10, 50, 5, 2),
            Err(LifecycleError::InvalidName(SmError::EmptyName))
        );
        assert_eq!(
            ServiceManifest::new("sm:zero-hb", 0, 50, 5, 2),
            Err(LifecycleError::ZeroHeartbeatTimeout)
        );
        assert_eq!(
            ServiceManifest::new("sm:zero-up", 10, 0, 5, 2),
            Err(LifecycleError::ZeroHealthyUptime)
        );

        let dma_manifest = sample_manifest().with_requires_dma(true);
        assert_eq!(
            ServiceLifecycle::new(dma_manifest, false),
            Err(LifecycleError::DmaRequiresIommu)
        );
        assert_eq!(
            dma_manifest.validate(false),
            Err(LifecycleError::DmaRequiresIommu)
        );
    }

    #[test]
    fn illegal_state_transitions_fail_closed() {
        let mut lc = ServiceLifecycle::new(sample_manifest(), false).unwrap();
        assert_eq!(
            lc.heartbeat(1, 10),
            Err(LifecycleError::InvalidTransition {
                from: ServiceState::Registered,
                to: ServiceState::Running
            })
        );
        assert_eq!(
            lc.begin_revoke(),
            Err(LifecycleError::InvalidTransition {
                from: ServiceState::Registered,
                to: ServiceState::Revoking
            })
        );
        assert_eq!(
            lc.finish_revoke(10),
            Err(LifecycleError::InvalidTransition {
                from: ServiceState::Registered,
                to: ServiceState::Backoff
            })
        );
    }
}
