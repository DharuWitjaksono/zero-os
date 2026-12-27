use crate::{arch_x86, percpu};
use arch::{ia32_star_value, USER_CODE_SELECTOR, USER_DATA_SELECTOR};
use core::arch::{asm, global_asm};
use core::ptr::addr_of;
use core::sync::atomic::{AtomicU64, Ordering};
use zero_abi::SyscallNumber;

const MSR_EFER: u32 = 0xC000_0080;
const MSR_STAR: u32 = 0xC000_0081;
const MSR_LSTAR: u32 = 0xC000_0082;
const MSR_FMASK: u32 = 0xC000_0084;
const EFER_SCE: u64 = 1 << 0;
const SYSCALL_KSTACK_SIZE: usize = 16 * 1024;
const USER_MIN_VA: u64 = 0x0000_0080_0000_0000;
const USER_MAX_VA: u64 = 0x0000_8000_0000_0000;
const SYSCALL_ERR_BAD_PTR: u64 = 0xFFFF_FFFF_FFFF_FFFE;

#[repr(C, align(16))]
#[derive(Copy, Clone)]
struct SyscallStack([u8; SYSCALL_KSTACK_SIZE]);

static mut SYSCALL_KSTACKS: [SyscallStack; percpu::MAX_CPUS] =
    [SyscallStack([0; SYSCALL_KSTACK_SIZE]); percpu::MAX_CPUS];
static mut RING3_TRAP_KSTACKS: [SyscallStack; percpu::MAX_CPUS] =
    [SyscallStack([0; SYSCALL_KSTACK_SIZE]); percpu::MAX_CPUS];

static RING3_PF_EXPECT_VA: AtomicU64 = AtomicU64::new(0);
static RING3_PF_ERR_MASK: AtomicU64 = AtomicU64::new(0x5);
static RING3_PF_ERR_EXPECT: AtomicU64 = AtomicU64::new(0x5);
static RING3_PF_ERR: AtomicU64 = AtomicU64::new(0);
static RING3_PF_CAUGHT: AtomicU64 = AtomicU64::new(0);
static RING3_SYSCALL_RET: AtomicU64 = AtomicU64::new(0);
static RING3_EXIT_CODE: AtomicU64 = AtomicU64::new(0);
static RING3_BAD_PTR_REJECTED: AtomicU64 = AtomicU64::new(0);
static RING3_KERNEL_SECRET: u64 = 0xDEAD_BEEF_CAFE_BABEu64;

#[derive(Debug, Clone, Copy)]
pub struct Ring3Result {
    pub syscall_ret: u64,
    pub pf_err: u64,
    pub pf_caught: bool,
    pub bad_ptr_rejected: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct ProcReadResult {
    pub reported: u64,
    pub pf_err: u64,
    pub pf_caught: bool,
}

extern "C" {
    fn zero_syscall_entry();
    fn zero_ring3_launch(
        user_rip: u64,
        user_rsp: u64,
        user_ss: u64,
        user_cs: u64,
        user_rflags: u64,
    );
    fn zero_ring3_resume();
}

global_asm!(
    r#"
.section .text
.global zero_syscall_entry
zero_syscall_entry:
    // Switch GS to kernel PerCpu block; offsets match PerCpu layout (16 = syscall_kstack_top, 24 = saved_user_rsp).
    swapgs
    mov gs:[24], rsp
    mov rsp, gs:[16]
    // SYS_EXIT (nr = 4): record exit code and return cleanly to saved kernel frame.
    cmp rax, {SYS_EXIT}
    je 3f
    push rcx
    push r11
    mov r8, rdx
    mov rsi, rdi
    mov rdx, r8
    mov rdi, rax
    call zero_syscall_dispatch
    pop r11
    pop rcx
    // Defend against non-canonical or kernel-range RCX before executing sysretq.
    mov r8, 0xFFFF800000000000
    test rcx, r8
    jnz 2f
    mov rsp, gs:[24]
    swapgs
    sysretq
3:
    mov rdi, rax
    call zero_record_exit_code
2:
    // Keep GS pointing at this CPU's PerCpu block so zero_ring3_resume reads gs:[40]/gs:[48].
    jmp zero_ring3_resume

.global zero_ring3_launch
zero_ring3_launch:
    push rbx
    push rbp
    push r12
    push r13
    push r14
    push r15
    // Save kernel resume frame in PerCpu (40 = ring3_resume_rsp, 48 = ring3_resume_rip).
    mov gs:[40], rsp
    lea rax, [rip + 1f]
    mov gs:[48], rax
    push rdx
    push rsi
    push r8
    push rcx
    push rdi
    // Clear user GS base (IA32_KERNEL_GS_BASE) before swapgs so Ring 3 never sees kernel PerCpu.
    mov ecx, 0xC0000102
    xor eax, eax
    xor edx, edx
    wrmsr
    swapgs
    iretq
1:
    pop r15
    pop r14
    pop r13
    pop r12
    pop rbp
    pop rbx
    ret

.global zero_ring3_resume
zero_ring3_resume:
    mov rsp, gs:[40]
    jmp gs:[48]
"#,
    SYS_EXIT = const SyscallNumber::Exit as u64,
);

/// Return `true` only when `[addr, addr + len)` is non-empty, strictly inside the PML4[1]+
/// user-space window (`[USER_MIN_VA, USER_MAX_VA)`), and does not overflow 64-bit bounds.
#[inline]
pub const fn validate_user_range(addr: u64, len: u64) -> bool {
    if len == 0 || addr < USER_MIN_VA || addr >= USER_MAX_VA {
        return false;
    }
    match addr.checked_add(len) {
        Some(end) => end <= USER_MAX_VA,
        None => false,
    }
}

#[no_mangle]
extern "sysv64" fn zero_syscall_dispatch(nr: u64, arg0: u64, arg1: u64) -> u64 {
    match SyscallNumber::from_raw(nr) {
        Some(SyscallNumber::Ping) => {
            if arg0 == 0x5A5A {
                0xA5A5
            } else {
                0xFFFF
            }
        }
        Some(SyscallNumber::Report) => {
            RING3_SYSCALL_RET.store(arg0, Ordering::Release);
            0
        }
        Some(SyscallNumber::ValidateUserPtr) => {
            if validate_user_range(arg0, arg1) {
                0
            } else {
                RING3_BAD_PTR_REJECTED.fetch_add(1, Ordering::AcqRel);
                SYSCALL_ERR_BAD_PTR
            }
        }
        Some(SyscallNumber::GetRing3IrqCount) => arch_x86::ring3_lapic_timer_ticks(),
        // Exit is handled directly in assembly before entering this dispatcher.
        Some(SyscallNumber::Exit) | None => 0xFFFF_FFFF_FFFF_FFFFu64,
    }
}

/// Called from `arch_x86` `#PF` stub. Returns to saved kernel frame if the fault matches the
/// deliberate Ring 3 supervisor-memory read test.
pub fn handle_expected_page_fault(err_code: u64, cr2: u64) -> bool {
    let expect = RING3_PF_EXPECT_VA.load(Ordering::Acquire);
    let mask = RING3_PF_ERR_MASK.load(Ordering::Acquire);
    let want = RING3_PF_ERR_EXPECT.load(Ordering::Acquire);
    if expect != 0 && cr2 == expect && (err_code & mask) == want {
        RING3_PF_EXPECT_VA.store(0, Ordering::Release);
        RING3_PF_ERR.store(err_code, Ordering::Release);
        RING3_PF_CAUGHT.store(1, Ordering::Release);
        unsafe {
            zero_ring3_resume();
        }
    }
    false
}

#[inline]
unsafe fn rdmsr(msr: u32) -> u64 {
    let lo: u32;
    let hi: u32;
    asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack));
    ((hi as u64) << 32) | (lo as u64)
}

#[inline]
unsafe fn wrmsr(msr: u32, val: u64) {
    let lo = val as u32;
    let hi = (val >> 32) as u32;
    asm!("wrmsr", in("ecx") msr, in("eax") lo, in("edx") hi, options(nomem, nostack));
}

pub fn secret_va() -> u64 {
    addr_of!(RING3_KERNEL_SECRET) as u64
}

/// Build the minimal Ring 3 test program in `dst`:
/// 1. `syscall` (`SYS_PING`, `rdi = 0x5A5A`) -> expects `rax = 0xA5A5` via `sysretq`.
/// 2. `syscall` (`SYS_REPORT`, `rdi = rax`) -> records `rax` back in kernel.
/// 3. Three negative `syscall` (`nr = 3`, `rdi = ptr`, `rdx = len`) calls directly from Ring 3:
///    kernel pointer, non-canonical VA, and range crossing `USER_MAX_VA`.
/// 4. `mov rax, [kernel_secret_va]` -> triggers hardware `#PF` (`err = 0x5`).
pub fn write_user_stub(dst: &mut [u8], kernel_secret_va: u64) {
    assert!(dst.len() >= 112, "user stub buffer too small");
    let mut off = 0usize;
    let emit = |dst: &mut [u8], off: &mut usize, bytes: &[u8]| {
        dst[*off..*off + bytes.len()].copy_from_slice(bytes);
        *off += bytes.len();
    };
    let emit_bad_ptr_syscall = |dst: &mut [u8], off: &mut usize, ptr: u64, len: u32| {
        emit(
            dst,
            off,
            &[0xB8, SyscallNumber::ValidateUserPtr as u8, 0x00, 0x00, 0x00],
        ); // mov eax, SYS_VALIDATE_USER_PTR
        emit(dst, off, &[0x48, 0xBF]); // movabs rdi, imm64
        emit(dst, off, &ptr.to_le_bytes());
        emit(dst, off, &[0xBA]); // mov edx, imm32
        emit(dst, off, &len.to_le_bytes());
        emit(dst, off, &[0x0F, 0x05]); // syscall
    };

    // 1. SYS_PING(0x5A5A) -> rax = 0xA5A5
    emit(
        dst,
        &mut off,
        &[0xB8, SyscallNumber::Ping as u8, 0x00, 0x00, 0x00],
    ); // mov eax, SYS_PING
    emit(dst, &mut off, &[0xBF, 0x5A, 0x5A, 0x00, 0x00]); // mov edi, 0x5A5A
    emit(dst, &mut off, &[0x0F, 0x05]); // syscall
                                        // 2. SYS_REPORT(rax)
    emit(dst, &mut off, &[0x48, 0x89, 0xC7]); // mov rdi, rax
    emit(
        dst,
        &mut off,
        &[0xB8, SyscallNumber::Report as u8, 0x00, 0x00, 0x00],
    ); // mov eax, SYS_REPORT
    emit(dst, &mut off, &[0x0F, 0x05]); // syscall
                                        // 3. Real Ring 3 negative pointer checks via SYSCALL (nr = 3)
    emit_bad_ptr_syscall(dst, &mut off, kernel_secret_va, 8);
    emit_bad_ptr_syscall(dst, &mut off, 0x0000_8000_0000_0000, 16);
    emit_bad_ptr_syscall(dst, &mut off, USER_MAX_VA - 4, 8);
    // 4. Deliberate supervisor read -> hardware #PF (err = 0x5)
    emit(dst, &mut off, &[0x48, 0xB9]); // movabs rcx, kernel_secret_va
    emit(dst, &mut off, &kernel_secret_va.to_le_bytes());
    emit(dst, &mut off, &[0x48, 0x8B, 0x01]); // mov rax, [rcx]
    emit(dst, &mut off, &[0x0F, 0x0B]); // ud2 (safety trap)
}

/// Enable `SYSCALL`/`SYSRET`, configure `TSS.rsp[0]`, enter real Ring 3
/// (`USER_CODE_SELECTOR`/`USER_DATA_SELECTOR`), verify `syscall`/`sysretq` roundtrip,
/// real Ring 3 negative pointer rejections (`nr = 3`), and supervisor-read `#PF` isolation.
pub unsafe fn run_ring3_isolation_test(user_code_va: u64, user_stack_top: u64) -> Ring3Result {
    ensure_syscall_abi();

    RING3_SYSCALL_RET.store(0, Ordering::Release);
    RING3_BAD_PTR_REJECTED.store(0, Ordering::Release);
    RING3_PF_ERR.store(0, Ordering::Release);
    RING3_PF_CAUGHT.store(0, Ordering::Release);
    RING3_PF_ERR_MASK.store(0x5, Ordering::Release);
    RING3_PF_ERR_EXPECT.store(0x5, Ordering::Release);
    RING3_PF_EXPECT_VA.store(secret_va(), Ordering::Release);

    // Positive user-range sanity check.
    assert_eq!(
        zero_syscall_dispatch(SyscallNumber::ValidateUserPtr as u64, user_code_va, 16),
        0
    );

    zero_ring3_launch(
        user_code_va,
        user_stack_top,
        USER_DATA_SELECTOR as u64,
        USER_CODE_SELECTOR as u64,
        0x002,
    );

    Ring3Result {
        syscall_ret: RING3_SYSCALL_RET.load(Ordering::Acquire),
        pf_err: RING3_PF_ERR.load(Ordering::Acquire),
        pf_caught: RING3_PF_CAUGHT.load(Ordering::Acquire) == 1,
        bad_ptr_rejected: RING3_BAD_PTR_REJECTED.load(Ordering::Acquire),
    }
}

/// Build a minimal Ring 3 stub that reads a `u64` at `target_va`, reports it via
/// `SYS_REPORT` (`nr = 2`), and exits cleanly via `SYS_EXIT` (`nr = 4`).
pub fn write_user_read_and_exit_stub(dst: &mut [u8], target_va: u64) {
    assert!(dst.len() >= 32, "user read stub buffer too small");
    let mut off = 0usize;
    let emit = |dst: &mut [u8], off: &mut usize, bytes: &[u8]| {
        dst[*off..*off + bytes.len()].copy_from_slice(bytes);
        *off += bytes.len();
    };
    // movabs rcx, target_va
    emit(dst, &mut off, &[0x48, 0xB9]);
    emit(dst, &mut off, &target_va.to_le_bytes());
    // mov rax, [rcx]
    emit(dst, &mut off, &[0x48, 0x8B, 0x01]);
    // mov rdi, rax; mov eax, SYS_REPORT; syscall
    emit(dst, &mut off, &[0x48, 0x89, 0xC7]);
    emit(
        dst,
        &mut off,
        &[0xB8, SyscallNumber::Report as u8, 0x00, 0x00, 0x00],
    );
    emit(dst, &mut off, &[0x0F, 0x05]);
    // mov eax, SYS_EXIT; syscall
    emit(
        dst,
        &mut off,
        &[0xB8, SyscallNumber::Exit as u8, 0x00, 0x00, 0x00],
    );
    emit(dst, &mut off, &[0x0F, 0x05]);
    // ud2 (safety trap)
    emit(dst, &mut off, &[0x0F, 0x0B]);
}

/// Enter Ring 3 under the currently loaded CR3 and run a user read-and-exit probe.
/// When `expect_pf_va != 0`, an expected `#PF` matching `(err_code & err_mask) == err_want`
/// at `expect_pf_va` resumes cleanly to the kernel instead of aborting.
pub unsafe fn run_ring3_read_probe(
    user_code_va: u64,
    user_stack_top: u64,
    expect_pf_va: u64,
    err_mask: u64,
    err_want: u64,
) -> ProcReadResult {
    let syscall_kstack_top = (addr_of!(SYSCALL_KSTACKS[0].0) as u64) + SYSCALL_KSTACK_SIZE as u64;
    let trap_kstack_top = (addr_of!(RING3_TRAP_KSTACKS[0].0) as u64) + SYSCALL_KSTACK_SIZE as u64;
    percpu::set_syscall_kstack_top(0, syscall_kstack_top);
    arch_x86::set_cpu_tss_rsp0(0, trap_kstack_top);

    RING3_SYSCALL_RET.store(0, Ordering::Release);
    RING3_PF_ERR.store(0, Ordering::Release);
    RING3_PF_CAUGHT.store(0, Ordering::Release);
    RING3_PF_ERR_MASK.store(err_mask, Ordering::Release);
    RING3_PF_ERR_EXPECT.store(err_want, Ordering::Release);
    RING3_PF_EXPECT_VA.store(expect_pf_va, Ordering::Release);

    zero_ring3_launch(
        user_code_va,
        user_stack_top,
        USER_DATA_SELECTOR as u64,
        USER_CODE_SELECTOR as u64,
        0x002,
    );

    RING3_PF_EXPECT_VA.store(0, Ordering::Release);
    ProcReadResult {
        reported: RING3_SYSCALL_RET.load(Ordering::Acquire),
        pf_err: RING3_PF_ERR.load(Ordering::Acquire),
        pf_caught: RING3_PF_CAUGHT.load(Ordering::Acquire) == 1,
    }
}

/// Build a Ring 3 stub that polls `SYS_GET_RING3_IRQ_COUNT` (`nr = 5`) with `IF = 1`
/// until at least one LAPIC timer interrupt (`0x41`) preempts CPL=3 (or 500k iterations),
/// reports the count via `SYS_REPORT` (`nr = 2`), and exits cleanly via `SYS_EXIT` (`nr = 4`).
pub fn write_user_irq_wait_stub(dst: &mut [u8]) {
    assert!(dst.len() >= 48, "user irq wait stub buffer too small");
    const CODE: [u8; 48] = [
        0x45,
        0x31,
        0xE4, // xor r12d, r12d
        0xF3,
        0x90, // pause
        0xB8,
        SyscallNumber::GetRing3IrqCount as u8,
        0x00,
        0x00,
        0x00, // mov eax, SYS_GET_RING3_IRQ_COUNT
        0x0F,
        0x05, // syscall
        0x48,
        0x85,
        0xC0, // test rax, rax
        0x75,
        0x0C, // jnz +12 (to SYS_REPORT)
        0x41,
        0xFF,
        0xC4, // inc r12d
        0x41,
        0x81,
        0xFC,
        0x20,
        0xA1,
        0x07,
        0x00, // cmp r12d, 500_000
        0x72,
        0xE6, // jb -26 (to pause)
        0x48,
        0x89,
        0xC7, // mov rdi, rax
        0xB8,
        SyscallNumber::Report as u8,
        0x00,
        0x00,
        0x00, // mov eax, SYS_REPORT
        0x0F,
        0x05, // syscall
        0xB8,
        SyscallNumber::Exit as u8,
        0x00,
        0x00,
        0x00, // mov eax, SYS_EXIT
        0x0F,
        0x05, // syscall
        0x0F,
        0x0B, // ud2
    ];
    dst[..CODE.len()].copy_from_slice(&CODE);
}

/// Run a Ring 3 stub with `RFLAGS = 0x202` (`IF = 1`) while the BSP LAPIC periodic timer (`0x41`)
/// is active, proving `swapgs` + 16-byte aligned IRQ entry/exit directly from CPL=3.
pub unsafe fn run_ring3_irq_probe(user_code_va: u64, user_stack_top: u64) -> u64 {
    let syscall_kstack_top = (addr_of!(SYSCALL_KSTACKS[0].0) as u64) + SYSCALL_KSTACK_SIZE as u64;
    let trap_kstack_top = (addr_of!(RING3_TRAP_KSTACKS[0].0) as u64) + SYSCALL_KSTACK_SIZE as u64;
    percpu::set_syscall_kstack_top(0, syscall_kstack_top);
    arch_x86::set_cpu_tss_rsp0(0, trap_kstack_top);

    RING3_SYSCALL_RET.store(0, Ordering::Release);
    RING3_PF_EXPECT_VA.store(0, Ordering::Release);

    arch_x86::start_ring3_irq_timer();
    zero_ring3_launch(
        user_code_va,
        user_stack_top,
        USER_DATA_SELECTOR as u64,
        USER_CODE_SELECTOR as u64,
        0x202,
    );
    arch_x86::stop_ring3_irq_timer();
    RING3_SYSCALL_RET.load(Ordering::Acquire)
}

#[no_mangle]
extern "sysv64" fn zero_record_exit_code(code: u64) {
    RING3_EXIT_CODE.store(code, Ordering::Release);
}

#[inline]
unsafe fn ensure_syscall_abi() {
    let syscall_kstack_top = (addr_of!(SYSCALL_KSTACKS[0].0) as u64) + SYSCALL_KSTACK_SIZE as u64;
    let trap_kstack_top = (addr_of!(RING3_TRAP_KSTACKS[0].0) as u64) + SYSCALL_KSTACK_SIZE as u64;
    percpu::set_syscall_kstack_top(0, syscall_kstack_top);
    arch_x86::set_cpu_tss_rsp0(0, trap_kstack_top);

    let efer = rdmsr(MSR_EFER);
    wrmsr(MSR_EFER, efer | EFER_SCE);
    wrmsr(MSR_STAR, ia32_star_value());
    wrmsr(MSR_LSTAR, zero_syscall_entry as *const () as u64);
    wrmsr(MSR_FMASK, 0x200);
}

/// Execute a validated Stage 8b-3 synthetic PE32+ fixture in Ring 3 and return
/// the captured `RAX` exit syscall number when the image invokes `syscall`.
///
/// Initializes the `SYSCALL`/`SYSRET` MSRs and kernel stacks explicitly so this
/// helper has no hidden call-order dependency on `run_ring3_isolation_test()`.
///
/// # Safety
/// Caller must ensure `entry_va` points to a mapped executable user page and
/// `user_stack_top` points to the top of a mapped writable user stack page in the
/// active `CR3` address space.
#[cfg(feature = "pe-loader-test")]
pub unsafe fn run_ring3_pe_entry(entry_va: u64, user_stack_top: u64) -> u64 {
    ensure_syscall_abi();

    RING3_SYSCALL_RET.store(0, Ordering::Release);
    RING3_EXIT_CODE.store(0, Ordering::Release);
    RING3_PF_EXPECT_VA.store(0, Ordering::Release);

    zero_ring3_launch(
        entry_va,
        user_stack_top,
        USER_DATA_SELECTOR as u64,
        USER_CODE_SELECTOR as u64,
        0x002,
    );

    RING3_EXIT_CODE.load(Ordering::Acquire)
}

/// Build a minimal Ring 3 stub that attempts a single byte write to `target_va`
/// and traps with `ud2` if the CPU unexpectedly permits the write.
#[cfg(feature = "pe-loader-test")]
pub fn write_user_write_probe_stub(dst: &mut [u8], target_va: u64) {
    assert!(dst.len() >= 16, "user write probe stub buffer too small");
    let mut off = 0usize;
    let emit = |dst: &mut [u8], off: &mut usize, bytes: &[u8]| {
        dst[*off..*off + bytes.len()].copy_from_slice(bytes);
        *off += bytes.len();
    };
    // movabs rcx, target_va
    emit(dst, &mut off, &[0x48, 0xB9]);
    emit(dst, &mut off, &target_va.to_le_bytes());
    // mov byte ptr [rcx], 0x42
    emit(dst, &mut off, &[0xC6, 0x01, 0x42]);
    // ud2 (safety trap if write unexpectedly succeeded)
    emit(dst, &mut off, &[0x0F, 0x0B]);
}
