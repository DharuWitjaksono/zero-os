use core::arch::global_asm;
use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{AtomicU64, Ordering};
use sched::{CpuContext, RoundRobinScheduler, TaskState};

const TASK_STACK_SIZE: usize = 16 * 1024;
const STEPS_PER_TASK: u64 = 3;

#[repr(C, align(16))]
struct TaskStack([u8; TASK_STACK_SIZE]);

static mut TASK_A_STACK: TaskStack = TaskStack([0; TASK_STACK_SIZE]);
static mut TASK_B_STACK: TaskStack = TaskStack([0; TASK_STACK_SIZE]);
static mut SCHEDULER: RoundRobinScheduler<4> = RoundRobinScheduler::new();

static TASK_A_STEPS: AtomicU64 = AtomicU64::new(0);
static TASK_B_STEPS: AtomicU64 = AtomicU64::new(0);

extern "C" {
    fn zero_context_switch(prev: *mut CpuContext, next: *const CpuContext);
}

global_asm!(
    r#"
.section .text
.global zero_context_switch
zero_context_switch:
    mov [rdi + 0],  r15
    mov [rdi + 8],  r14
    mov [rdi + 16], r13
    mov [rdi + 24], r12
    mov [rdi + 32], rbx
    mov [rdi + 40], rbp
    mov [rdi + 48], rsp

    mov r15, [rsi + 0]
    mov r14, [rsi + 8]
    mov r13, [rsi + 16]
    mov r12, [rsi + 24]
    mov rbx, [rsi + 32]
    mov rbp, [rsi + 40]
    mov rsp, [rsi + 48]
    ret
"#
);

fn prepare_task_stack(stack: &mut TaskStack, entry: extern "sysv64" fn() -> !) -> u64 {
    let top = (addr_of!(stack.0) as u64) + TASK_STACK_SIZE as u64;
    // Place return address at top - 16 so after `ret` pops 8 bytes,
    // `entry` begins with RSP % 16 == 8 per SysV64 ABI.
    let init_rsp = top - 16;
    unsafe {
        (init_rsp as *mut u64).write(entry as *const () as u64);
    }
    init_rsp
}

fn yield_now() {
    let sched = unsafe { &mut *addr_of_mut!(SCHEDULER) };
    if let Some((prev, next)) = sched.schedule_ptrs() {
        unsafe {
            zero_context_switch(prev, next);
        }
    }
}

fn finish_current_and_yield() -> ! {
    let sched = unsafe { &mut *addr_of_mut!(SCHEDULER) };
    if let Some(id) = sched.current() {
        let _ = sched.mark_finished(id);
    }
    yield_now();
    crate::halt_loop()
}

extern "sysv64" fn task_a_entry() -> ! {
    for _ in 0..STEPS_PER_TASK {
        TASK_A_STEPS.fetch_add(1, Ordering::Relaxed);
        yield_now();
    }
    finish_current_and_yield()
}

extern "sysv64" fn task_b_entry() -> ! {
    for _ in 0..STEPS_PER_TASK {
        TASK_B_STEPS.fetch_add(1, Ordering::Relaxed);
        yield_now();
    }
    finish_current_and_yield()
}

pub fn run_scheduler_self_test() -> (u64, u64, u64) {
    TASK_A_STEPS.store(0, Ordering::Relaxed);
    TASK_B_STEPS.store(0, Ordering::Relaxed);

    let sched = unsafe { &mut *addr_of_mut!(SCHEDULER) };
    *sched = RoundRobinScheduler::new();

    // Slot 0 represents the current boot thread (its RSP is captured on first switch).
    let _boot_id = sched.spawn(0).expect("spawn boot task failed");

    let rsp_a = prepare_task_stack(unsafe { &mut *addr_of_mut!(TASK_A_STACK) }, task_a_entry);
    let rsp_b = prepare_task_stack(unsafe { &mut *addr_of_mut!(TASK_B_STACK) }, task_b_entry);
    let id_a = sched.spawn(rsp_a).expect("spawn task A failed");
    let id_b = sched.spawn(rsp_b).expect("spawn task B failed");

    loop {
        let a_done = sched.state(id_a) == Some(TaskState::Finished);
        let b_done = sched.state(id_b) == Some(TaskState::Finished);
        if a_done && b_done {
            break;
        }
        yield_now();
    }

    let a_steps = TASK_A_STEPS.load(Ordering::Relaxed);
    let b_steps = TASK_B_STEPS.load(Ordering::Relaxed);
    let switches = sched.total_switches();
    assert_eq!(a_steps, STEPS_PER_TASK);
    assert_eq!(b_steps, STEPS_PER_TASK);
    assert!(switches >= 6);
    (switches, a_steps, b_steps)
}
