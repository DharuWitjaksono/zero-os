use core::arch::global_asm;
use core::ptr::{copy_nonoverlapping, write_volatile};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use acpi::MadtSummary;
use pmm::PAGE_SIZE;
use sync::Spinlock;

use crate::{arch_x86, percpu};

pub const TRAMPOLINE_PHYS: u64 = 0x8000;
const GDT_BASE_PHYS: u64 = 0x8200;
const GDTR_PHYS: u64 = 0x8230;
const PM32_FAR_PTR_PHYS: u64 = 0x8240;
const LM64_FAR_PTR_PHYS: u64 = 0x8248;

const MB_PML4_PHYS: u64 = 0x8100;
const MB_ENTRY_ADDR: u64 = 0x8108;
const MB_STACK_TOP: u64 = 0x8110;
const MB_CPU_ID: u64 = 0x8118;
const MB_APIC_ID: u64 = 0x8120;
const MB_REQUIRE_NX: u64 = 0x8128;
const MB_AP_FEATURE_ERROR: u64 = 0x8130;

const AP_STACK_BYTES: usize = 16 * 1024;
const ITERS_PER_CPU: u64 = 1000;
const PIT_CH0_PORT: u16 = 0x40;
const PIT_COMMAND_PORT: u16 = 0x43;
const PIT_RELOAD_100_HZ: u32 = 11_931;
const INIT_ASSERT_WAIT_PIT_STEPS: u32 = 23_864; // mode-3 count decrements by 2 per PIT clock
const SIPI_GAP_WAIT_PIT_STEPS: u32 = 478; // approximately 200 us at 2 count steps per PIT clock
const AP_STARTUP_TIMEOUT_PIT_STEPS: u32 = 2_386_364; // approximately 1 second

static LAPIC_BASE: AtomicU64 = AtomicU64::new(lapic::DEFAULT_LAPIC_BASE);
static AP_READY: AtomicBool = AtomicBool::new(false);
static SMP_COUNTER: AtomicU64 = AtomicU64::new(0);
static SMP_LOCK: Spinlock<u64> = Spinlock::new(0);
static SMP_DONE_MASK: AtomicU64 = AtomicU64::new(0);

#[repr(C, align(16))]
struct ApStack([u8; AP_STACK_BYTES]);

static mut AP_STACKS: [ApStack; percpu::MAX_CPUS] = [
    ApStack([0; AP_STACK_BYTES]),
    ApStack([0; AP_STACK_BYTES]),
    ApStack([0; AP_STACK_BYTES]),
    ApStack([0; AP_STACK_BYTES]),
    ApStack([0; AP_STACK_BYTES]),
    ApStack([0; AP_STACK_BYTES]),
    ApStack([0; AP_STACK_BYTES]),
    ApStack([0; AP_STACK_BYTES]),
];

global_asm!(
    ".global ap_trampoline_start",
    ".global ap_trampoline_pm32",
    ".global ap_trampoline_lm64",
    ".global ap_trampoline_end",
    ".code16",
    "ap_trampoline_start:",
    "cli",
    "cld",
    "xor ax, ax",
    "mov ds, ax",
    "mov es, ax",
    "mov ss, ax",
    "lgdt [0x8230]",
    "mov eax, cr0",
    "or eax, 1",
    "mov cr0, eax",
    "jmp fword ptr [0x8240]",
    ".code32",
    "ap_trampoline_pm32:",
    "mov ax, 0x10",
    "mov ds, ax",
    "mov es, ax",
    "mov ss, ax",
    "mov eax, cr4",
    "or eax, 0x620",
    "mov cr4, eax",
    "mov eax, [0x8100]",
    "mov cr3, eax",
    // NX is a per-CPU feature. The BSP communicates whether NXE is required
    // before SIPI; an AP lacking NX must stop before enabling paging with NX PTEs.
    "mov esi, 0x100",
    "mov eax, 0x80000000",
    "cpuid",
    "cmp eax, 0x80000001",
    "jb 2f",
    "mov eax, 0x80000001",
    "cpuid",
    "bt edx, 20",
    "jc 1f",
    "2:",
    "cmp dword ptr [0x8128], 0",
    "je 3f",
    "mov dword ptr [0x8130], 1",
    "cli",
    "4:",
    "hlt",
    "jmp 4b",
    "1:",
    "or esi, 0x800",
    "3:",
    "mov ecx, 0xC0000080",
    "rdmsr",
    "or eax, esi",
    "wrmsr",
    "mov ecx, 0x277",
    "mov eax, 0x00070406",
    "mov edx, 0x00070406",
    "wrmsr",
    "mov eax, cr0",
    "and eax, 0xFFFFFFFB",
    "or eax, 0x80010002",
    "mov cr0, eax",
    "jmp fword ptr [0x8248]",
    ".code64",
    "ap_trampoline_lm64:",
    "mov ax, 0x20",
    "mov ds, ax",
    "mov es, ax",
    "mov ss, ax",
    "mov rsp, [0x8110]",
    "mov rdi, [0x8118]",
    "mov rsi, [0x8120]",
    "mov rax, [0x8108]",
    "call rax",
    "2:",
    "cli",
    "hlt",
    "jmp 2b",
    "ap_trampoline_end:",
);

extern "C" {
    static ap_trampoline_start: u8;
    static ap_trampoline_pm32: u8;
    static ap_trampoline_lm64: u8;
    static ap_trampoline_end: u8;
}

#[cfg(test)]
mod timing_tests {
    use super::pit_counter_delta;

    #[test]
    fn pit_delta_handles_countdown_and_reload() {
        assert_eq!(pit_counter_delta(10_000, 9_000, 11_931), 1_000);
        assert_eq!(pit_counter_delta(100, 11_900, 11_931), 131);
        // Mode 3 odd reload (11_931) loads N - 1 = 11_930 on wrap.
        assert_eq!(pit_counter_delta(1, 11_930, 11_931), 2);
        assert_eq!(pit_counter_delta(0, 11_930, 11_931), 1);
        // Out-of-range latched sample must not underflow/wrap to u32::MAX.
        assert_eq!(pit_counter_delta(100, 65_000, 11_931), 0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmpResult {
    pub online_cpus: usize,
    pub expected_cpus: usize,
    pub atomic_count: u64,
    pub lock_count: u64,
}

#[inline]
fn pit_counter_delta(previous: u16, current: u16, reload: u32) -> u32 {
    if current <= previous {
        u32::from(previous - current)
    } else {
        (u32::from(previous) + reload).saturating_sub(u32::from(current))
    }
}

/// Read a latched channel-0 PIT count without depending on IRQ delivery.
#[inline]
unsafe fn read_pit_channel0() -> u16 {
    core::arch::asm!(
        "out dx, al",
        in("dx") PIT_COMMAND_PORT,
        in("al") 0x00u8,
        options(nomem, nostack, preserves_flags)
    );
    let low: u8;
    let high: u8;
    core::arch::asm!(
        "in al, dx",
        in("dx") PIT_CH0_PORT,
        out("al") low,
        options(nomem, nostack, preserves_flags)
    );
    core::arch::asm!(
        "in al, dx",
        in("dx") PIT_CH0_PORT,
        out("al") high,
        options(nomem, nostack, preserves_flags)
    );
    u16::from_le_bytes([low, high])
}

/// Wait for measured PIT input-clock progress; this remains functional with IF=0.
unsafe fn wait_pit_counter_steps(target: u32) {
    let mut previous = read_pit_channel0();
    let mut elapsed = 0u32;
    while elapsed < target {
        let current = read_pit_channel0();
        elapsed = elapsed.saturating_add(pit_counter_delta(previous, current, PIT_RELOAD_100_HZ));
        previous = current;
        core::hint::spin_loop();
    }
}

/// Poll a condition with a hardware-timed deadline instead of a CPU-speed-dependent spin count.
unsafe fn wait_until_pit_counter_steps<F>(target: u32, mut condition: F) -> bool
where
    F: FnMut() -> bool,
{
    let mut previous = read_pit_channel0();
    let mut elapsed = 0u32;
    while elapsed < target {
        if condition() {
            return true;
        }
        let current = read_pit_channel0();
        elapsed = elapsed.saturating_add(pit_counter_delta(previous, current, PIT_RELOAD_100_HZ));
        previous = current;
        core::hint::spin_loop();
    }
    condition()
}

/// Mask legacy PIC delivery for the complete INIT/SIPI startup protocol.
unsafe fn mask_legacy_pic() {
    core::arch::asm!("cli", options(nomem, nostack));
    core::arch::asm!(
        "out dx, al",
        in("dx") 0x21u16,
        in("al") 0xFFu8,
        options(nomem, nostack, preserves_flags)
    );
    core::arch::asm!(
        "out dx, al",
        in("dx") 0xA1u16,
        in("al") 0xFFu8,
        options(nomem, nostack, preserves_flags)
    );
}

/// Restore the kernel's configured PIT-only legacy PIC routing.
unsafe fn restore_legacy_pic() {
    core::arch::asm!(
        "out dx, al",
        in("dx") 0x21u16,
        in("al") 0xFEu8,
        options(nomem, nostack, preserves_flags)
    );
    core::arch::asm!(
        "out dx, al",
        in("dx") 0xA1u16,
        in("al") 0xFFu8,
        options(nomem, nostack, preserves_flags)
    );
}

fn bump_counters(cpu_id: usize) {
    for _ in 0..ITERS_PER_CPU {
        SMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut g = SMP_LOCK.lock();
        *g = g.wrapping_add(1);
    }
    SMP_DONE_MASK.fetch_or(1u64 << cpu_id, Ordering::Release);
}

extern "sysv64" fn ap_entry(cpu_id: u64, apic_id: u64) -> ! {
    let base = LAPIC_BASE.load(Ordering::Acquire);
    // Load this AP's unique GDT/TSS/Double-Fault IST stack and shared IDT before setting GS_BASE.
    // SAFETY: Each AP runs with a unique `cpu_id < MAX_CPUS` assigned by BSP.
    unsafe {
        arch_x86::load_cpu_gdt_tss(cpu_id as usize);
        arch_x86::load_shared_idt();
    }
    // SAFETY: Each AP runs with a unique `cpu_id < MAX_CPUS` assigned by BSP.
    let (_id, gs_ok) = unsafe { percpu::init_cpu(cpu_id as usize, apic_id as u32) };
    assert!(gs_ok, "AP PerCpu GS_BASE init failed");
    // SAFETY: `base` is the validated identity-mapped xAPIC MMIO page.
    unsafe {
        lapic::enable(base, 0xFF).expect("AP Local APIC enable failed");
    }
    AP_READY.store(true, Ordering::Release);
    bump_counters(cpu_id as usize);
    loop {
        // Keep interrupts enabled so APs service fixed-vector TLB shootdown IPIs (`0x40`).
        // SAFETY: AP completed its SMP self-test and parks cleanly with shared IDT loaded.
        unsafe {
            core::arch::asm!("sti; hlt", options(nomem, nostack));
        }
    }
}

unsafe fn write_far_ptr32(addr: u64, offset: u32, selector: u16) {
    write_volatile(addr as *mut u32, offset);
    write_volatile((addr + 4) as *mut u16, selector);
}

unsafe fn install_trampoline(pml4_phys: u64) {
    let start = &ap_trampoline_start as *const u8 as usize;
    let pm32 = &ap_trampoline_pm32 as *const u8 as usize;
    let lm64 = &ap_trampoline_lm64 as *const u8 as usize;
    let end = &ap_trampoline_end as *const u8 as usize;
    let len = end - start;
    assert!(len <= (MB_PML4_PHYS - TRAMPOLINE_PHYS) as usize);
    assert!(len < PAGE_SIZE as usize);

    // Zero the trampoline page before writing code, GDT, and mailbox fields.
    core::ptr::write_bytes(TRAMPOLINE_PHYS as *mut u8, 0, PAGE_SIZE as usize);
    copy_nonoverlapping(start as *const u8, TRAMPOLINE_PHYS as *mut u8, len);

    let gdt: [u64; 5] = [
        0x0000_0000_0000_0000, // 0x00 null
        0x00CF_9A00_0000_FFFF, // 0x08 32-bit flat code
        0x00CF_9200_0000_FFFF, // 0x10 32-bit flat data
        0x00AF_9A00_0000_FFFF, // 0x18 64-bit long-mode code
        0x00CF_9200_0000_FFFF, // 0x20 64-bit data
    ];
    for (i, desc) in gdt.iter().enumerate() {
        write_volatile((GDT_BASE_PHYS + (i as u64) * 8) as *mut u64, *desc);
    }

    // 6-byte GDTR (limit: u16, base: u32) at 0x8230 (byte writes avoid unaligned u32 write_volatile).
    let limit = (core::mem::size_of_val(&gdt) - 1) as u16;
    let base = GDT_BASE_PHYS as u32;
    let mut gdtr = [0u8; 6];
    gdtr[0..2].copy_from_slice(&limit.to_le_bytes());
    gdtr[2..6].copy_from_slice(&base.to_le_bytes());
    for (i, b) in gdtr.iter().enumerate() {
        write_volatile((GDTR_PHYS + i as u64) as *mut u8, *b);
    }

    let pm32_phys = (TRAMPOLINE_PHYS as usize + (pm32 - start)) as u32;
    let lm64_phys = (TRAMPOLINE_PHYS as usize + (lm64 - start)) as u32;
    write_far_ptr32(PM32_FAR_PTR_PHYS, pm32_phys, 0x08);
    write_far_ptr32(LM64_FAR_PTR_PHYS, lm64_phys, 0x18);

    write_volatile(MB_PML4_PHYS as *mut u64, pml4_phys);
    write_volatile(
        MB_ENTRY_ADDR as *mut u64,
        ap_entry as *const () as usize as u64,
    );

    // If the BSP enabled NXE, every AP sharing its page tables must support NX.
    let efer_lo: u32;
    let efer_hi: u32;
    core::arch::asm!(
        "rdmsr",
        in("ecx") 0xC000_0080u32,
        out("eax") efer_lo,
        out("edx") efer_hi,
        options(nomem, nostack, preserves_flags)
    );
    let require_nx = ((efer_hi as u64) << 32 | efer_lo as u64) & (1 << 11) != 0;
    write_volatile(MB_REQUIRE_NX as *mut u32, if require_nx { 1 } else { 0 });
    write_volatile(MB_AP_FEATURE_ERROR as *mut u32, 0);
}

/// Bring up all enabled Application Processors listed in `madt` via INIT-SIPI-SIPI
/// and verify cross-core atomic + `Spinlock` contention.
///
/// # Safety
/// Must be called once from the BSP after `CR3` identity-maps `0..4 GiB` and
/// the BSP `PerCpu` / `LAPIC` are initialized.
pub unsafe fn bring_up_aps(
    lapic_base: u64,
    bsp_apic_id: u8,
    madt: MadtSummary,
    pml4_phys: u64,
) -> SmpResult {
    // Keep BSP interrupts disabled and mask legacy PIC delivery while the AP startup
    // protocol is in progress. PIT channel 0 is polled directly for calibrated waits.
    mask_legacy_pic();
    LAPIC_BASE.store(lapic_base, Ordering::Release);
    arch_x86::set_lapic_base(lapic_base);
    SMP_COUNTER.store(0, Ordering::Release);
    SMP_DONE_MASK.store(0, Ordering::Release);
    *SMP_LOCK.lock() = 0;

    crate::fb::checkpoint(4, "04.1 TRAMP");
    install_trampoline(pml4_phys);
    crate::fb::checkpoint(5, "04.2 IPI");

    let total_madt = madt.local_apic_count;
    assert!(
        total_madt <= madt.local_apic_ids.len(),
        "MADT Local APIC count exceeds parser capacity"
    );
    let madt_ids = &madt.local_apic_ids[..total_madt];
    let mut bsp_seen = false;
    for (idx, &apic_id) in madt_ids.iter().enumerate() {
        if apic_id == bsp_apic_id {
            if bsp_seen {
                panic!("MADT contains duplicate BSP Local APIC ID {}", bsp_apic_id);
            }
            bsp_seen = true;
        }
        if madt_ids[..idx].contains(&apic_id) {
            panic!("MADT contains duplicate Local APIC ID {}", apic_id);
        }
    }
    if !bsp_seen {
        panic!(
            "BSP Local APIC ID {} is absent from all {} MADT processor entries",
            bsp_apic_id, total_madt
        );
    }

    let expected_cpus = total_madt.clamp(1, percpu::MAX_CPUS);
    let mut online_cpus = 1usize;
    let mut expected_mask = 1u64; // bit 0 for BSP

    let mut next_cpu_id = 1usize;
    // Reserve logical CPU 0 for the BSP, even when firmware lists it after AP entries.
    // Start at most MAX_CPUS - 1 APs; remaining valid MADT processors stay offline.
    for &apic_id in madt_ids {
        if apic_id == bsp_apic_id {
            continue;
        }
        if next_cpu_id >= percpu::MAX_CPUS {
            break;
        }
        let cpu_id = next_cpu_id;
        next_cpu_id += 1;

        let stack_base = core::ptr::addr_of!(AP_STACKS[cpu_id].0) as u64;
        let stack_top = (stack_base + AP_STACK_BYTES as u64) & !0xF;
        write_volatile(MB_STACK_TOP as *mut u64, stack_top);
        write_volatile(MB_CPU_ID as *mut u64, cpu_id as u64);
        write_volatile(MB_APIC_ID as *mut u64, apic_id as u64);
        AP_READY.store(false, Ordering::Release);
        write_volatile(MB_AP_FEATURE_ERROR as *mut u32, 0);

        lapic::send_init_ipi(lapic_base, apic_id, true).expect("INIT assert failed");
        wait_pit_counter_steps(INIT_ASSERT_WAIT_PIT_STEPS);
        lapic::send_init_ipi(lapic_base, apic_id, false).expect("INIT deassert failed");
        wait_pit_counter_steps(SIPI_GAP_WAIT_PIT_STEPS);

        lapic::send_sipi(lapic_base, apic_id, TRAMPOLINE_PHYS).expect("SIPI #1 failed");
        wait_pit_counter_steps(SIPI_GAP_WAIT_PIT_STEPS);
        if !AP_READY.load(Ordering::Acquire) {
            // The preceding PIT wait already satisfies the minimum inter-SIPI delay.
            lapic::send_sipi(lapic_base, apic_id, TRAMPOLINE_PHYS).expect("SIPI #2 failed");
        }

        let ap_ready = wait_until_pit_counter_steps(AP_STARTUP_TIMEOUT_PIT_STEPS, || {
            AP_READY.load(Ordering::Acquire)
        });
        if core::ptr::read_volatile(MB_AP_FEATURE_ERROR as *const u32) != 0 {
            panic!(
                "AP {} lacks NX support required by BSP page tables",
                apic_id
            );
        }
        if !ap_ready {
            // Do not reuse the shared trampoline mailbox for another AP: a late AP could
            // otherwise consume the next CPU's stack/ID and falsely satisfy AP_READY.
            panic!(
                "AP {} failed to reach ready state before startup timeout",
                apic_id
            );
        }
        online_cpus += 1;
        expected_mask |= 1u64 << cpu_id;
    }

    // BSP participates in the same contended atomic + Spinlock workload.
    bump_counters(0);

    let smp_complete = wait_until_pit_counter_steps(AP_STARTUP_TIMEOUT_PIT_STEPS, || {
        (SMP_DONE_MASK.load(Ordering::Acquire) & expected_mask) == expected_mask
    });
    let completed_mask = SMP_DONE_MASK.load(Ordering::Acquire);
    if !smp_complete || (completed_mask & expected_mask) != expected_mask {
        panic!(
            "SMP AP initialization incomplete: completed=0x{:x} expected=0x{:x}",
            completed_mask, expected_mask
        );
    }

    restore_legacy_pic();

    SmpResult {
        online_cpus,
        expected_cpus,
        atomic_count: SMP_COUNTER.load(Ordering::Acquire),
        lock_count: *SMP_LOCK.lock(),
    }
}
