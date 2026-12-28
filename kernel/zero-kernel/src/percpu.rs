use core::arch::asm;
use core::ptr::addr_of_mut;

const MSR_GS_BASE: u32 = 0xC000_0101;
const MSR_KERNEL_GS_BASE: u32 = 0xC000_0102;
pub const MAX_CPUS: usize = 8;

/// Per-CPU state block stored at `IA32_GS_BASE` / `IA32_KERNEL_GS_BASE`.
/// Field order at offsets 0/8/12/16/24/32/40/48 is fixed for assembly access via `gs:[offset]`.
#[repr(C, align(64))]
pub struct PerCpu {
    pub self_ptr: u64,
    pub cpu_id: u32,
    pub apic_id: u32,
    pub syscall_kstack_top: u64,
    pub saved_user_rsp: u64,
    pub online: u64,
    pub ring3_resume_rsp: u64,
    pub ring3_resume_rip: u64,
}

const _: () = {
    assert!(core::mem::offset_of!(PerCpu, self_ptr) == 0);
    assert!(core::mem::offset_of!(PerCpu, cpu_id) == 8);
    assert!(core::mem::offset_of!(PerCpu, syscall_kstack_top) == 16);
    assert!(core::mem::offset_of!(PerCpu, saved_user_rsp) == 24);
    assert!(core::mem::offset_of!(PerCpu, ring3_resume_rsp) == 40);
    assert!(core::mem::offset_of!(PerCpu, ring3_resume_rip) == 48);
};

impl PerCpu {
    pub const fn empty() -> Self {
        Self {
            self_ptr: 0,
            cpu_id: 0,
            apic_id: 0,
            syscall_kstack_top: 0,
            saved_user_rsp: 0,
            online: 0,
            ring3_resume_rsp: 0,
            ring3_resume_rip: 0,
        }
    }
}

static mut PER_CPU: [PerCpu; MAX_CPUS] = [
    PerCpu::empty(),
    PerCpu::empty(),
    PerCpu::empty(),
    PerCpu::empty(),
    PerCpu::empty(),
    PerCpu::empty(),
    PerCpu::empty(),
    PerCpu::empty(),
];

#[inline]
unsafe fn wrmsr(msr: u32, val: u64) {
    let lo = val as u32;
    let hi = (val >> 32) as u32;
    asm!("wrmsr", in("ecx") msr, in("eax") lo, in("edx") hi, options(nomem, nostack));
}

#[inline]
unsafe fn rdmsr(msr: u32) -> u64 {
    let lo: u32;
    let hi: u32;
    asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack));
    ((hi as u64) << 32) | (lo as u64)
}

/// Initialize the `PerCpu` slot for `cpu_id` and point both `IA32_GS_BASE` and
/// `IA32_KERNEL_GS_BASE` at it so `gs:[0]` resolves cleanly to this CPU's block.
///
/// # Safety
/// Must be called once per physical CPU with a unique `cpu_id < MAX_CPUS`.
pub unsafe fn init_cpu(cpu_id: usize, apic_id: u32) -> (u32, bool) {
    assert!(cpu_id < MAX_CPUS, "cpu_id exceeds MAX_CPUS");
    let slot = &mut (*addr_of_mut!(PER_CPU))[cpu_id];
    let addr = slot as *mut PerCpu as u64;
    slot.self_ptr = addr;
    slot.cpu_id = cpu_id as u32;
    slot.apic_id = apic_id;
    slot.online = 1;

    wrmsr(MSR_GS_BASE, addr);
    wrmsr(MSR_KERNEL_GS_BASE, addr);

    let read_back: u64;
    asm!("mov {}, gs:[0]", out(reg) read_back, options(nomem, nostack, preserves_flags));
    let msr_ok =
        rdmsr(MSR_GS_BASE) == addr && rdmsr(MSR_KERNEL_GS_BASE) == addr && read_back == addr;
    (slot.cpu_id, msr_ok)
}

/// Set the syscall kernel stack top in `PER_CPU[cpu_id]`, read via `gs:[16]` after `swapgs`.
///
/// # Safety
/// Must be called with `cpu_id < MAX_CPUS` for the owning CPU before enabling `SYSCALL` on it.
pub unsafe fn set_syscall_kstack_top(cpu_id: usize, top: u64) {
    assert!(cpu_id < MAX_CPUS, "cpu_id exceeds MAX_CPUS");
    let slot = &mut (*addr_of_mut!(PER_CPU))[cpu_id];
    slot.syscall_kstack_top = top;
}

/// Read the current CPU's logical ID (`PerCpu::cpu_id`) from `gs:[8]`.
///
/// # Safety
/// `IA32_GS_BASE` must point to this CPU's initialized `PerCpu` block.
#[inline]
pub unsafe fn current_cpu_id() -> u32 {
    let id: u32;
    asm!("mov {:e}, gs:[8]", out(reg) id, options(nomem, nostack, preserves_flags));
    id
}
