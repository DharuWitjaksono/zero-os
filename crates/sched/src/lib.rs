#![no_std]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedError {
    QueueFull,
    InvalidTaskId,
    TaskNotRunnable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Empty,
    Ready,
    Running,
    Finished,
}

/// Callee-saved x86-64 register frame used by `zero_context_switch`.
/// Field order matches the push/pop sequence in assembly verbatim.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CpuContext {
    pub r15: u64,
    pub r14: u64,
    pub r13: u64,
    pub r12: u64,
    pub rbx: u64,
    pub rbp: u64,
    pub rsp: u64,
}

impl CpuContext {
    pub const fn empty() -> Self {
        Self {
            r15: 0,
            r14: 0,
            r13: 0,
            r12: 0,
            rbx: 0,
            rbp: 0,
            rsp: 0,
        }
    }

    pub const fn with_rsp(rsp: u64) -> Self {
        Self {
            r15: 0,
            r14: 0,
            r13: 0,
            r12: 0,
            rbx: 0,
            rbp: 0,
            rsp,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TaskSlot {
    pub state: TaskState,
    pub ctx: CpuContext,
}

impl TaskSlot {
    pub const fn empty() -> Self {
        Self {
            state: TaskState::Empty,
            ctx: CpuContext::empty(),
        }
    }
}

/// Fixed-capacity clean-room round-robin scheduler (no heap allocation).
pub struct RoundRobinScheduler<const MAX_TASKS: usize> {
    slots: [TaskSlot; MAX_TASKS],
    current: Option<usize>,
    switches: u64,
}

impl<const MAX_TASKS: usize> Default for RoundRobinScheduler<MAX_TASKS> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const MAX_TASKS: usize> RoundRobinScheduler<MAX_TASKS> {
    pub const fn new() -> Self {
        Self {
            slots: [TaskSlot::empty(); MAX_TASKS],
            current: None,
            switches: 0,
        }
    }

    /// Register a new task slot starting with the given stack pointer.
    ///
    /// # Verification Contract
    /// - `requires`: at least one `TaskState::Empty` slot exists.
    /// - `ensures`: first task spawned becomes `Running` (current); subsequent tasks
    ///   become `Ready`. Returns slot index `< MAX_TASKS`.
    /// - `error`: returns `Err(SchedError::QueueFull)` when no empty slot remains.
    pub fn spawn(&mut self, initial_rsp: u64) -> Result<usize, SchedError> {
        let idx = self
            .slots
            .iter()
            .position(|s| s.state == TaskState::Empty)
            .ok_or(SchedError::QueueFull)?;

        let state = if self.current.is_none() {
            self.current = Some(idx);
            TaskState::Running
        } else {
            TaskState::Ready
        };

        self.slots[idx] = TaskSlot {
            state,
            ctx: CpuContext::with_rsp(initial_rsp),
        };
        Ok(idx)
    }

    pub const fn current(&self) -> Option<usize> {
        self.current
    }

    pub const fn total_switches(&self) -> u64 {
        self.switches
    }

    pub fn state(&self, id: usize) -> Option<TaskState> {
        self.slots.get(id).map(|s| s.state)
    }

    pub fn context_mut(&mut self, id: usize) -> Option<&mut CpuContext> {
        self.slots.get_mut(id).map(|s| &mut s.ctx)
    }

    pub fn context(&self, id: usize) -> Option<&CpuContext> {
        self.slots.get(id).map(|s| &s.ctx)
    }

    /// Advance round-robin selection from `current` to the next `Ready` task.
    ///
    /// # Verification Contract
    /// - `requires`: `self.current` is `Some(prev)`.
    /// - `ensures`: if another `Ready` task exists, `prev` becomes `Ready` (unless
    ///   already `Finished`), `next` becomes `Running`, `self.switches` increments by 1,
    ///   and `Some((prev, next))` is returned with `prev != next`.
    /// - `error`: returns `None` when no other `Ready` task is available.
    pub fn pick_next(&mut self) -> Option<(usize, usize)> {
        let prev = self.current?;
        for offset in 1..MAX_TASKS {
            let candidate = (prev + offset) % MAX_TASKS;
            if self.slots[candidate].state == TaskState::Ready {
                if self.slots[prev].state == TaskState::Running {
                    self.slots[prev].state = TaskState::Ready;
                }
                self.slots[candidate].state = TaskState::Running;
                self.current = Some(candidate);
                self.switches = self.switches.saturating_add(1);
                return Some((prev, candidate));
            }
        }
        None
    }

    /// Mark an active or ready task as `Finished`.
    ///
    /// # Verification Contract
    /// - `requires`: `id < MAX_TASKS` and slot is not `Empty`.
    /// - `ensures`: slot state becomes `TaskState::Finished`.
    /// - `error`: returns `InvalidTaskId` or `TaskNotRunnable`.
    pub fn mark_finished(&mut self, id: usize) -> Result<(), SchedError> {
        let slot = self.slots.get_mut(id).ok_or(SchedError::InvalidTaskId)?;
        if slot.state == TaskState::Empty {
            return Err(SchedError::TaskNotRunnable);
        }
        slot.state = TaskState::Finished;
        Ok(())
    }

    /// Return raw pointers `(prev_ctx_mut, next_ctx_const)` after calling `pick_next()`.
    pub fn schedule_ptrs(&mut self) -> Option<(*mut CpuContext, *const CpuContext)> {
        let (prev, next) = self.pick_next()?;
        let base = self.slots.as_mut_ptr();
        unsafe {
            let prev_ptr = core::ptr::addr_of_mut!((*base.add(prev)).ctx);
            let next_ptr = core::ptr::addr_of!((*base.add(next)).ctx);
            Some((prev_ptr, next_ptr))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_robin_rotates_and_wraps() {
        let mut sched = RoundRobinScheduler::<4>::new();
        let t0 = sched.spawn(0x1000).unwrap();
        let t1 = sched.spawn(0x2000).unwrap();
        let t2 = sched.spawn(0x3000).unwrap();
        assert_eq!((t0, t1, t2), (0, 1, 2));
        assert_eq!(sched.current(), Some(0));

        assert_eq!(sched.pick_next(), Some((0, 1)));
        assert_eq!(sched.pick_next(), Some((1, 2)));
        assert_eq!(sched.pick_next(), Some((2, 0)));
        assert_eq!(sched.total_switches(), 3);
    }

    #[test]
    fn finished_tasks_are_skipped() {
        let mut sched = RoundRobinScheduler::<3>::new();
        let t0 = sched.spawn(0x1000).unwrap();
        let t1 = sched.spawn(0x2000).unwrap();
        let t2 = sched.spawn(0x3000).unwrap();
        assert_eq!(sched.pick_next(), Some((t0, t1)));
        sched.mark_finished(t1).unwrap();
        assert_eq!(sched.pick_next(), Some((t1, t2)));
        assert_eq!(sched.pick_next(), Some((t2, t0)));
        sched.mark_finished(t2).unwrap();
        assert_eq!(sched.pick_next(), None);
        assert_eq!(sched.state(t1), Some(TaskState::Finished));
        assert_eq!(sched.state(t2), Some(TaskState::Finished));
    }

    #[test]
    fn rejects_queue_full_and_invalid_task_ids() {
        let mut sched = RoundRobinScheduler::<2>::new();
        assert_eq!(sched.spawn(0x1000), Ok(0));
        assert_eq!(sched.spawn(0x2000), Ok(1));
        assert_eq!(sched.spawn(0x3000), Err(SchedError::QueueFull));
        assert_eq!(sched.mark_finished(9), Err(SchedError::InvalidTaskId));

        let mut empty = RoundRobinScheduler::<2>::new();
        assert_eq!(empty.mark_finished(0), Err(SchedError::TaskNotRunnable));
        assert_eq!(empty.pick_next(), None);
    }
}
