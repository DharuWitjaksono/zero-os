use crate::{percpu::MAX_CPUS, serial};
use arch::{
    Gdt64, Idt64, Tss64, DOUBLE_FAULT_IST_INDEX, DOUBLE_FAULT_VECTOR, KERNEL_CODE_SELECTOR,
    KERNEL_DATA_SELECTOR, PAGE_FAULT_VECTOR, PIC1_OFFSET, PIC2_OFFSET, TIMER_VECTOR, TSS_SELECTOR,
};
use core::arch::{asm, global_asm};
use core::fmt::Write;
use core::mem::size_of;
use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(feature = "desktop")]
use core::sync::atomic::{AtomicU8, AtomicUsize};

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;
const PIC_EOI: u8 = 0x20;

const PIT_CMD: u16 = 0x43;
const PIT_CH0_DATA: u16 = 0x40;

const DOUBLE_FAULT_STACK_SIZE: usize = 16 * 1024;
const TARGET_TIMER_HZ: u32 = 100;
pub const TLB_SHOOTDOWN_VECTOR: u8 = 0x40;
pub const LAPIC_TIMER_VECTOR: u8 = 0x41;
#[cfg(feature = "desktop")]
pub const KEYBOARD_VECTOR: u8 = PIC1_OFFSET + 1;
#[cfg(feature = "desktop")]
const PS2_DATA_PORT: u16 = 0x60;
#[cfg(feature = "desktop")]
const KBD_RING_SIZE: usize = 16;

#[repr(C, align(16))]
#[derive(Copy, Clone)]
struct AlignedStack([u8; DOUBLE_FAULT_STACK_SIZE]);

static mut DOUBLE_FAULT_STACKS: [AlignedStack; MAX_CPUS] =
    [AlignedStack([0; DOUBLE_FAULT_STACK_SIZE]); MAX_CPUS];
static mut TSS_LIST: [Tss64; MAX_CPUS] = [const { Tss64::new() }; MAX_CPUS];
static mut GDT_LIST: [Gdt64; MAX_CPUS] = [const { Gdt64::new() }; MAX_CPUS];
// Shared read-only across all CPUs once initialized by the BSP.
static mut IDT: Idt64 = Idt64::new();

static TIMER_TICKS: AtomicU64 = AtomicU64::new(0);
static LAPIC_TIMER_TICKS: AtomicU64 = AtomicU64::new(0);
static LAPIC_TIMER_FROM_RING3: AtomicU64 = AtomicU64::new(0);
static ACTIVE_LAPIC_BASE: AtomicU64 = AtomicU64::new(0);
// Serializes concurrent shootdown initiators across CPUs; `zero_tlb_ipi_handler` never acquires it.
static TLB_SHOOTDOWN_LOCK: sync::Spinlock<()> = sync::Spinlock::new(());
static TLB_SHOOTDOWN_VA: AtomicU64 = AtomicU64::new(0);
static TLB_SHOOTDOWN_ACKS: AtomicU64 = AtomicU64::new(0);
static TLB_SHOOTDOWN_FLUSH_CACHE: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "desktop")]
static KBD_RING: [AtomicU8; KBD_RING_SIZE] = [const { AtomicU8::new(0) }; KBD_RING_SIZE];
#[cfg(feature = "desktop")]
static KBD_HEAD: AtomicUsize = AtomicUsize::new(0);
#[cfg(feature = "desktop")]
static KBD_TAIL: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TlbShootdownError {
    LapicNotInitialized,
    IpiFailed,
    Timeout { acks: u64, expected: u64 },
}

extern "C" {
    static zero_exc_table: [u64; 32];
    fn zero_timer_irq_stub();
    #[cfg(feature = "desktop")]
    fn zero_keyboard_irq_stub();
    fn zero_tlb_ipi_stub();
    fn zero_lapic_timer_stub();
    fn zero_pf_stub();
    fn zero_spurious_irq7_stub();
    fn zero_spurious_irq15_stub();
    fn zero_noop_irq_stub();
}

global_asm!(
    r#"
.macro EXC_NO_ERR_STUB vec
.global zero_exc_stub_\vec
zero_exc_stub_\vec:
    cli
    push 0
    mov rdi, \vec
    mov rsi, [rsp]
    mov rdx, [rsp + 8]
    xor ecx, ecx
    test qword ptr [rsp + 16], 3
    jz 1f
    mov rcx, [rsp + 32]
1:
    and rsp, -16
    cld
    call zero_exception_handler
.endm

.macro EXC_ERR_STUB vec
.global zero_exc_stub_\vec
zero_exc_stub_\vec:
    cli
    mov rdi, \vec
    mov rsi, [rsp]
    mov rdx, [rsp + 8]
    xor ecx, ecx
    test qword ptr [rsp + 16], 3
    jz 1f
    mov rcx, [rsp + 32]
1:
    and rsp, -16
    cld
    call zero_exception_handler
.endm

EXC_NO_ERR_STUB 0
EXC_NO_ERR_STUB 1
EXC_NO_ERR_STUB 2
EXC_NO_ERR_STUB 3
EXC_NO_ERR_STUB 4
EXC_NO_ERR_STUB 5
EXC_NO_ERR_STUB 6
EXC_NO_ERR_STUB 7
EXC_ERR_STUB 8
EXC_NO_ERR_STUB 9
EXC_ERR_STUB 10
EXC_ERR_STUB 11
EXC_ERR_STUB 12
EXC_ERR_STUB 13
EXC_ERR_STUB 14
EXC_NO_ERR_STUB 15
EXC_NO_ERR_STUB 16
EXC_ERR_STUB 17
EXC_NO_ERR_STUB 18
EXC_NO_ERR_STUB 19
EXC_NO_ERR_STUB 20
EXC_ERR_STUB 21
EXC_NO_ERR_STUB 22
EXC_NO_ERR_STUB 23
EXC_NO_ERR_STUB 24
EXC_NO_ERR_STUB 25
EXC_NO_ERR_STUB 26
EXC_NO_ERR_STUB 27
EXC_NO_ERR_STUB 28
EXC_ERR_STUB 29
EXC_ERR_STUB 30
EXC_NO_ERR_STUB 31

.section .rodata
.align 8
.global zero_exc_table
zero_exc_table:
    .quad zero_exc_stub_0
    .quad zero_exc_stub_1
    .quad zero_exc_stub_2
    .quad zero_exc_stub_3
    .quad zero_exc_stub_4
    .quad zero_exc_stub_5
    .quad zero_exc_stub_6
    .quad zero_exc_stub_7
    .quad zero_exc_stub_8
    .quad zero_exc_stub_9
    .quad zero_exc_stub_10
    .quad zero_exc_stub_11
    .quad zero_exc_stub_12
    .quad zero_exc_stub_13
    .quad zero_exc_stub_14
    .quad zero_exc_stub_15
    .quad zero_exc_stub_16
    .quad zero_exc_stub_17
    .quad zero_exc_stub_18
    .quad zero_exc_stub_19
    .quad zero_exc_stub_20
    .quad zero_exc_stub_21
    .quad zero_exc_stub_22
    .quad zero_exc_stub_23
    .quad zero_exc_stub_24
    .quad zero_exc_stub_25
    .quad zero_exc_stub_26
    .quad zero_exc_stub_27
    .quad zero_exc_stub_28
    .quad zero_exc_stub_29
    .quad zero_exc_stub_30
    .quad zero_exc_stub_31

.section .text
.global zero_timer_irq_stub
zero_timer_irq_stub:
    push rax
    push rcx
    push rdx
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    // Frame after 9 pushes (72B): RIP at +72, CS at +80.
    test qword ptr [rsp + 80], 3
    jz 1f
    swapgs
1:
    // Preserve the interrupt stack, then align the call stack per System V AMD64 ABI.
    mov rax, rsp
    and rsp, -16
    sub rsp, 16
    mov [rsp], rax
    cld
    call zero_timer_irq_handler
    mov rsp, [rsp]
    test qword ptr [rsp + 80], 3
    jz 2f
    swapgs
2:
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rax
    iretq

.global zero_tlb_ipi_stub
zero_tlb_ipi_stub:
    push rax
    push rcx
    push rdx
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    test qword ptr [rsp + 80], 3
    jz 1f
    swapgs
1:
    mov rax, rsp
    and rsp, -16
    sub rsp, 16
    mov [rsp], rax
    cld
    call zero_tlb_ipi_handler
    mov rsp, [rsp]
    test qword ptr [rsp + 80], 3
    jz 2f
    swapgs
2:
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rax
    iretq

.global zero_lapic_timer_stub
zero_lapic_timer_stub:
    push rax
    push rcx
    push rdx
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    test qword ptr [rsp + 80], 3
    jz 1f
    swapgs
    mov rdi, 1
    jmp 2f
1:
    xor edi, edi
2:
    mov rax, rsp
    and rsp, -16
    sub rsp, 16
    mov [rsp], rax
    cld
    call zero_lapic_timer_handler
    mov rsp, [rsp]
    test qword ptr [rsp + 80], 3
    jz 3f
    swapgs
3:
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rax
    iretq

.global zero_pf_stub
zero_pf_stub:
    cli
    // Error-code frame: err at +0, RIP at +8, CS at +16.
    test qword ptr [rsp + 16], 3
    jz 1f
    swapgs
1:
    mov rdi, [rsp]
    mov rsi, cr2
    mov rdx, [rsp + 8]
    and rsp, -16
    // Interrupt gates do not clear DF; restore the SysV ABI requirement before Rust.
    cld
    call zero_pf_handler

.global zero_spurious_irq7_stub
zero_spurious_irq7_stub:
    push rax
    mov al, 0x0B
    out 0x20, al
    in al, 0x20
    test al, 0x80
    jz 1f
    mov al, 0x20
    out 0x20, al
1:
    pop rax
    iretq

.global zero_spurious_irq15_stub
zero_spurious_irq15_stub:
    push rax
    mov al, 0x0B
    out 0xA0, al
    in al, 0xA0
    test al, 0x80
    jz 1f
    mov al, 0x20
    out 0xA0, al
1:
    mov al, 0x20
    out 0x20, al
    pop rax
    iretq

.global zero_noop_irq_stub
zero_noop_irq_stub:
    iretq
"#
);

#[inline]
unsafe fn outb(port: u16, val: u8) {
    asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

#[cfg(feature = "desktop")]
#[inline]
unsafe fn inb(port: u16) -> u8 {
    let val: u8;
    asm!("in al, dx", in("dx") port, out("al") val, options(nomem, nostack, preserves_flags));
    val
}

#[cfg(feature = "desktop")]
global_asm!(
    r#"
.section .text
.global zero_keyboard_irq_stub
zero_keyboard_irq_stub:
    push rax
    push rcx
    push rdx
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11
    test qword ptr [rsp + 80], 3
    jz 1f
    swapgs
1:
    mov rax, rsp
    and rsp, -16
    sub rsp, 16
    mov [rsp], rax
    cld
    call zero_keyboard_irq_handler
    mov rsp, [rsp]
    test qword ptr [rsp + 80], 3
    jz 2f
    swapgs
2:
    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rax
    iretq
"#
);

#[cfg(feature = "desktop")]
#[no_mangle]
extern "sysv64" fn zero_keyboard_irq_handler() {
    let scancode = unsafe { inb(PS2_DATA_PORT) };
    let head = KBD_HEAD.load(Ordering::Relaxed);
    let next = (head + 1) % KBD_RING_SIZE;
    if next != KBD_TAIL.load(Ordering::Acquire) {
        KBD_RING[head].store(scancode, Ordering::Relaxed);
        KBD_HEAD.store(next, Ordering::Release);
    }
    unsafe {
        outb(PIC1_CMD, PIC_EOI);
    }
}

/// Pop the oldest PS/2 Scancode Set 1 byte captured by IRQ1 (`0x21`), if any.
#[cfg(feature = "desktop")]
pub fn pop_scancode() -> Option<u8> {
    let tail = KBD_TAIL.load(Ordering::Relaxed);
    if tail == KBD_HEAD.load(Ordering::Acquire) {
        return None;
    }
    let scancode = KBD_RING[tail].load(Ordering::Relaxed);
    KBD_TAIL.store((tail + 1) % KBD_RING_SIZE, Ordering::Release);
    Some(scancode)
}

/// Unmask IRQ1 (PS/2 keyboard) alongside IRQ0 (PIT timer) on the master PIC.
///
/// # Safety
/// Must be called on the BSP after `init_shared_idt` has installed `KEYBOARD_VECTOR`.
#[cfg(feature = "desktop")]
pub unsafe fn enable_keyboard_irq() {
    outb(PIC1_DATA, 0xFC);
}

#[inline]
unsafe fn io_wait() {
    outb(0x80, 0);
}

#[no_mangle]
extern "sysv64" fn zero_exception_handler(
    vector: u64,
    err_code: u64,
    rip: u64,
    fault_rsp: u64,
) -> ! {
    if vector == PAGE_FAULT_VECTOR as u64 {
        let cr2: u64;
        unsafe {
            asm!("mov {}, cr2", out(reg) cr2, options(nomem, nostack, preserves_flags));
        }
        crate::fb::paint_exception(vector, err_code, Some(cr2), rip, None);
        let _ = writeln!(
            serial::SerialPort,
            "CPU_EXCEPTION: vector={} err=0x{:x} cr2=0x{:x} rip=0x{:x}",
            vector,
            err_code,
            cr2,
            rip
        );
    } else if vector == 13 {
        #[repr(C, packed)]
        struct Gdtr {
            limit: u16,
            base: u64,
        }
        let cr3: u64;
        let mut gdtr = Gdtr { limit: 0, base: 0 };
        unsafe {
            asm!("mov {}, cr3", out(reg) cr3, options(nomem, nostack, preserves_flags));
            asm!("sgdt [{}]", in(reg) &mut gdtr, options(nostack, preserves_flags));
        }
        let gdtr_limit = gdtr.limit;
        let gdtr_base = gdtr.base;
        let (gdt5, gdt6) = if gdtr_limit >= 0x37
            && (gdtr_base & 7) == 0
            && gdtr_base >= 0x1000
            && gdtr_base
                .checked_add(0x38)
                .is_some_and(|end| end <= 0x1_0000_0000)
        {
            unsafe {
                (
                    Some(core::ptr::read_volatile((gdtr_base + 0x28) as *const u64)),
                    Some(core::ptr::read_volatile((gdtr_base + 0x30) as *const u64)),
                )
            }
        } else {
            (None, None)
        };
        let iret_frame = if (fault_rsp & 7) == 0
            && fault_rsp >= 0x1000
            && fault_rsp
                .checked_add(40)
                .is_some_and(|end| end <= 0x1_0000_0000)
        {
            unsafe {
                Some([
                    core::ptr::read_volatile(fault_rsp as *const u64),
                    core::ptr::read_volatile((fault_rsp + 8) as *const u64),
                    core::ptr::read_volatile((fault_rsp + 16) as *const u64),
                    core::ptr::read_volatile((fault_rsp + 24) as *const u64),
                    core::ptr::read_volatile((fault_rsp + 32) as *const u64),
                ])
            }
        } else {
            None
        };
        let diag = crate::fb::GpDiag {
            cr3,
            gdtr_base,
            gdtr_limit,
            gdt5,
            gdt6,
            fault_rsp,
            iret_frame,
        };
        crate::fb::paint_exception(vector, err_code, None, rip, Some(&diag));
        let _ = writeln!(
            serial::SerialPort,
            "CPU_EXCEPTION: vector=13 err=0x{:x} rip=0x{:x} cr3=0x{:x} sgdt=0x{:x}/0x{:x} gdt5={:?} gdt6={:?} frsp=0x{:x} iret={:?}",
            err_code,
            rip,
            cr3,
            gdtr_base,
            gdtr_limit,
            gdt5,
            gdt6,
            fault_rsp,
            iret_frame
        );
    } else {
        crate::fb::paint_exception(vector, err_code, None, rip, None);
        let _ = writeln!(
            serial::SerialPort,
            "CPU_EXCEPTION: vector={} err=0x{:x} rip=0x{:x}",
            vector,
            err_code,
            rip
        );
    }
    #[cfg(feature = "qemu-debug-exit")]
    crate::qemu_exit(0x11);
    crate::halt_loop();
}

#[no_mangle]
extern "sysv64" fn zero_pf_handler(err_code: u64, cr2: u64, rip: u64) -> ! {
    let _ = crate::ring3_test::handle_expected_page_fault(err_code, cr2);
    crate::fb::paint_exception(14, err_code, Some(cr2), rip, None);
    let _ = writeln!(
        serial::SerialPort,
        "CPU_EXCEPTION: vector=14 err=0x{:x} cr2=0x{:x} rip=0x{:x}",
        err_code,
        cr2,
        rip
    );
    #[cfg(feature = "qemu-debug-exit")]
    crate::qemu_exit(0x11);
    crate::halt_loop();
}

/// Set `TSS_LIST[cpu_id].rsp[0]` for Ring 3 -> Ring 0 trap/interrupt stack switching.
///
/// # Safety
/// Must be called with a unique `cpu_id < MAX_CPUS` for the owning CPU.
pub unsafe fn set_cpu_tss_rsp0(cpu_id: usize, rsp0: u64) {
    assert!(cpu_id < MAX_CPUS, "cpu_id exceeds MAX_CPUS");
    let tss = &mut (*addr_of_mut!(TSS_LIST))[cpu_id];
    tss.rsp[0] = rsp0;
}

#[no_mangle]
extern "sysv64" fn zero_timer_irq_handler() {
    TIMER_TICKS.fetch_add(1, Ordering::Relaxed);
    unsafe {
        outb(PIC1_CMD, PIC_EOI);
    }
}

#[no_mangle]
extern "sysv64" fn zero_tlb_ipi_handler() {
    if TLB_SHOOTDOWN_FLUSH_CACHE.load(Ordering::Acquire) {
        // SAFETY: The AP is in the shared kernel address space and is quiescent until EOI/ACK.
        unsafe { flush_local_cache_and_tlb() };
    } else {
        let va = TLB_SHOOTDOWN_VA.load(Ordering::Acquire);
        unsafe {
            asm!("invlpg [{}]", in(reg) va, options(nostack, preserves_flags));
        }
    }
    let base = ACTIVE_LAPIC_BASE.load(Ordering::Acquire);
    if base != 0 {
        unsafe {
            let _ = lapic::eoi(base);
        }
    }
    // Acknowledge only after EOI so the initiator cannot queue another same-vector IPI
    // while this AP still has the previous shootdown interrupt in service.
    TLB_SHOOTDOWN_ACKS.fetch_add(1, Ordering::Release);
}

#[no_mangle]
extern "sysv64" fn zero_lapic_timer_handler(from_ring3: u64) {
    LAPIC_TIMER_TICKS.fetch_add(1, Ordering::Relaxed);
    if from_ring3 != 0 {
        LAPIC_TIMER_FROM_RING3.fetch_add(1, Ordering::Release);
    }
    let base = ACTIVE_LAPIC_BASE.load(Ordering::Acquire);
    if base != 0 {
        unsafe {
            let _ = lapic::eoi(base);
        }
    }
}

/// Return how many LAPIC timer interrupts (`0x41`) were taken directly from CPL=3 (`cs & 3 == 3`).
pub fn ring3_lapic_timer_ticks() -> u64 {
    LAPIC_TIMER_FROM_RING3.load(Ordering::Acquire)
}

/// Start the BSP LAPIC periodic timer (`0x41`) for dynamic Ring 3 (`IF = 1`) preemption verification.
///
/// # Safety
/// `ACTIVE_LAPIC_BASE` must hold a valid mapped xAPIC MMIO page.
pub unsafe fn start_ring3_irq_timer() {
    let base = ACTIVE_LAPIC_BASE.load(Ordering::Acquire);
    assert!(base != 0, "LAPIC base not set before Ring 3 IRQ probe");
    LAPIC_TIMER_FROM_RING3.store(0, Ordering::Release);
    lapic::start_periodic_timer(base, LAPIC_TIMER_VECTOR, 100_000)
        .expect("LAPIC periodic timer start failed for Ring 3 IRQ probe");
}

/// Stop and mask the BSP LAPIC timer after the Ring 3 (`IF = 1`) preemption probe finishes.
///
/// # Safety
/// `ACTIVE_LAPIC_BASE` must hold a valid mapped xAPIC MMIO page.
pub unsafe fn stop_ring3_irq_timer() {
    let base = ACTIVE_LAPIC_BASE.load(Ordering::Acquire);
    if base != 0 {
        let _ = lapic::stop_timer(base);
    }
}

/// Record the validated identity-mapped xAPIC MMIO base for EOI and IPI helpers.
pub fn set_lapic_base(base: u64) {
    assert!(base != 0 && (base & 0xFFF) == 0);
    ACTIVE_LAPIC_BASE.store(base, Ordering::Release);
}

/// Invalidate this CPU's TLB and paging-structure caches, then flush its data/instruction caches.
///
/// # Safety
/// Must run at CPL 0 with a valid active CR3. Callers must ensure other CPUs cannot access the
/// affected memory until their corresponding TLB/cache flushes have completed.
pub unsafe fn flush_local_cache_and_tlb() {
    let cr4: u64;
    asm!("mov {}, cr4", out(reg) cr4, options(nostack, preserves_flags));
    if (cr4 & (1 << 7)) != 0 {
        // Toggling PGE invalidates global as well as non-global translations.
        let without_pge = cr4 & !(1 << 7);
        asm!("mov cr4, {}", in(reg) without_pge, options(nostack, preserves_flags));
        asm!("mov cr4, {}", in(reg) cr4, options(nostack, preserves_flags));
    } else {
        // With PGE clear, reloading CR3 invalidates the current address space's translations.
        let cr3: u64;
        asm!("mov {}, cr3", out(reg) cr3, options(nostack, preserves_flags));
        asm!("mov cr3, {}", in(reg) cr3, options(nostack, preserves_flags));
    }

    // Intel's PAT transition sequence invalidates TLBs before flushing caches. This prevents
    // stale cacheable translations from refilling cache lines after WBINVD has completed.
    asm!("wbinvd", options(nostack, preserves_flags));
}

/// Flush caches and TLBs on the BSP and every online AP after changing MMIO memory types.
///
/// # Safety
/// The active LAPIC base must be valid when APs are online. All APs must be parked with
/// interrupts enabled and the shared IDT loaded; no CPU or device-facing software path may
/// access the affected MMIO ranges until this function returns.
pub unsafe fn trigger_mmio_cache_tlb_shootdown(
    expected_ap_count: usize,
) -> Result<u64, TlbShootdownError> {
    let _guard = TLB_SHOOTDOWN_LOCK.lock();
    flush_local_cache_and_tlb();
    if expected_ap_count == 0 {
        return Ok(0);
    }

    let base = ACTIVE_LAPIC_BASE.load(Ordering::Acquire);
    if base == 0 {
        return Err(TlbShootdownError::LapicNotInitialized);
    }

    TLB_SHOOTDOWN_ACKS.store(0, Ordering::Release);
    TLB_SHOOTDOWN_FLUSH_CACHE.store(true, Ordering::Release);
    if lapic::send_fixed_ipi_all_excluding_self(base, TLB_SHOOTDOWN_VECTOR).is_err() {
        TLB_SHOOTDOWN_FLUSH_CACHE.store(false, Ordering::Release);
        return Err(TlbShootdownError::IpiFailed);
    }

    let target = expected_ap_count as u64;
    let mut spins = 0u32;
    while TLB_SHOOTDOWN_ACKS.load(Ordering::Acquire) < target && spins < 10_000_000 {
        core::hint::spin_loop();
        spins += 1;
    }
    let acks = TLB_SHOOTDOWN_ACKS.load(Ordering::Acquire);
    TLB_SHOOTDOWN_FLUSH_CACHE.store(false, Ordering::Release);
    if acks < target {
        return Err(TlbShootdownError::Timeout {
            acks,
            expected: target,
        });
    }
    Ok(acks)
}

/// Invalidate `va` on the local CPU and broadcast a TLB shootdown IPI (`0x40`) to all APs,
/// serialized by `TLB_SHOOTDOWN_LOCK` and returning `Err` on timeout or IPI failure.
///
/// # Safety
/// `ACTIVE_LAPIC_BASE` must hold a valid mapped xAPIC base when `expected_ap_count > 0`,
/// and all online APs must have interrupts enabled (`sti; hlt`) with the shared IDT loaded.
/// Must not be called from inside an interrupt handler or while holding another lock that
/// `zero_tlb_ipi_handler` or an AP waiting on `TLB_SHOOTDOWN_LOCK` could contend on.
pub unsafe fn trigger_tlb_shootdown(
    va: u64,
    expected_ap_count: usize,
) -> Result<u64, TlbShootdownError> {
    let _guard = TLB_SHOOTDOWN_LOCK.lock();
    asm!("invlpg [{}]", in(reg) va, options(nostack, preserves_flags));
    if expected_ap_count == 0 {
        return Ok(0);
    }
    let base = ACTIVE_LAPIC_BASE.load(Ordering::Acquire);
    if base == 0 {
        return Err(TlbShootdownError::LapicNotInitialized);
    }
    TLB_SHOOTDOWN_FLUSH_CACHE.store(false, Ordering::Release);
    TLB_SHOOTDOWN_VA.store(va, Ordering::Release);
    TLB_SHOOTDOWN_ACKS.store(0, Ordering::Release);
    lapic::send_fixed_ipi_all_excluding_self(base, TLB_SHOOTDOWN_VECTOR)
        .map_err(|_| TlbShootdownError::IpiFailed)?;

    let target = expected_ap_count as u64;
    let mut spins = 0u32;
    while TLB_SHOOTDOWN_ACKS.load(Ordering::Acquire) < target && spins < 10_000_000 {
        core::hint::spin_loop();
        spins += 1;
    }
    let acks = TLB_SHOOTDOWN_ACKS.load(Ordering::Acquire);
    if acks < target {
        return Err(TlbShootdownError::Timeout {
            acks,
            expected: target,
        });
    }
    Ok(acks)
}

/// Verify the BSP Local APIC periodic timer (`LAPIC_TIMER_VECTOR = 0x41`) fires at least
/// 3 ticks, then stop and mask it.
///
/// # Safety
/// `lapic_base` must be the validated identity-mapped xAPIC MMIO page.
pub unsafe fn verify_bsp_lapic_timer(lapic_base: u64) -> u64 {
    ACTIVE_LAPIC_BASE.store(lapic_base, Ordering::Release);
    LAPIC_TIMER_TICKS.store(0, Ordering::Release);
    lapic::start_periodic_timer(lapic_base, LAPIC_TIMER_VECTOR, 100_000)
        .expect("LAPIC periodic timer start failed");
    asm!("sti", options(nomem, nostack));
    let mut spins = 0u32;
    while LAPIC_TIMER_TICKS.load(Ordering::Relaxed) < 3 && spins < 50_000_000 {
        core::hint::spin_loop();
        spins += 1;
    }
    asm!("cli", options(nomem, nostack));
    let _ = lapic::stop_timer(lapic_base);
    LAPIC_TIMER_TICKS.load(Ordering::Relaxed)
}

unsafe fn remap_pic_and_unmask_timer() {
    // ICW1: start initialization sequence (cascade mode, ICW4 needed).
    outb(PIC1_CMD, 0x11);
    io_wait();
    outb(PIC2_CMD, 0x11);
    io_wait();

    // ICW2: vector offsets (IRQ0..7 -> 0x20..0x27, IRQ8..15 -> 0x28..0x2F).
    outb(PIC1_DATA, PIC1_OFFSET);
    io_wait();
    outb(PIC2_DATA, PIC2_OFFSET);
    io_wait();

    // ICW3: master has slave at IRQ2, slave cascade identity is 2.
    outb(PIC1_DATA, 0x04);
    io_wait();
    outb(PIC2_DATA, 0x02);
    io_wait();

    // ICW4: 8086/88 mode.
    outb(PIC1_DATA, 0x01);
    io_wait();
    outb(PIC2_DATA, 0x01);
    io_wait();

    // Mask all IRQs except IRQ0 (PIT timer) on master PIC.
    outb(PIC1_DATA, 0xFE);
    outb(PIC2_DATA, 0xFF);
}

unsafe fn init_pit(hz: u32) {
    let divisor = arch::pit_divisor(hz).expect("invalid PIT frequency");
    // Channel 0, lobyte/hibyte, mode 3 (square wave), binary.
    outb(PIT_CMD, 0x36);
    outb(PIT_CH0_DATA, (divisor & 0xFF) as u8);
    outb(PIT_CH0_DATA, ((divisor >> 8) & 0xFF) as u8);
}

/// Load a unique GDT, TSS, and Double-Fault IST stack for `cpu_id`.
///
/// Preserves `IA32_GS_BASE` and `IA32_KERNEL_GS_BASE` across the `mov gs, ax` selector reload
/// so BSP/AP callers keep their active `PerCpu` block intact.
///
/// # Safety
/// Must be called once per physical CPU with a unique `cpu_id < MAX_CPUS`.
pub unsafe fn load_cpu_gdt_tss(cpu_id: usize) {
    const MSR_GS_BASE: u32 = 0xC000_0101;
    const MSR_KERNEL_GS_BASE: u32 = 0xC000_0102;
    let rdmsr = |msr: u32| -> u64 {
        let lo: u32;
        let hi: u32;
        asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack));
        ((hi as u64) << 32) | (lo as u64)
    };
    let wrmsr = |msr: u32, val: u64| {
        let lo = val as u32;
        let hi = (val >> 32) as u32;
        asm!("wrmsr", in("ecx") msr, in("eax") lo, in("edx") hi, options(nomem, nostack));
    };

    assert!(cpu_id < MAX_CPUS, "cpu_id exceeds MAX_CPUS");
    let saved_gs_base = rdmsr(MSR_GS_BASE);
    let saved_kernel_gs_base = rdmsr(MSR_KERNEL_GS_BASE);

    let df_stack_top = (addr_of!((*addr_of!(DOUBLE_FAULT_STACKS))[cpu_id].0) as u64)
        + DOUBLE_FAULT_STACK_SIZE as u64;
    let tss = &mut (*addr_of_mut!(TSS_LIST))[cpu_id];
    tss.ist[0] = df_stack_top;

    let gdt = &mut (*addr_of_mut!(GDT_LIST))[cpu_id];
    gdt.set_tss(addr_of!(*tss) as u64, (size_of::<Tss64>() - 1) as u32)
        .expect("GDT TSS install failed");

    let gdt_ptr = gdt.pointer();
    asm!(
        "lgdt [{gdt_ptr}]",
        "push {code_sel}",
        "lea rax, [rip + 2f]",
        "push rax",
        "retfq",
        "2:",
        "mov ax, {data_sel}",
        "mov ds, ax",
        "mov es, ax",
        "mov ss, ax",
        "xor ax, ax",
        "mov fs, ax",
        "mov gs, ax",
        gdt_ptr = in(reg) &gdt_ptr,
        code_sel = const KERNEL_CODE_SELECTOR as u64,
        data_sel = const KERNEL_DATA_SELECTOR,
        lateout("rax") _,
    );

    wrmsr(MSR_GS_BASE, saved_gs_base);
    wrmsr(MSR_KERNEL_GS_BASE, saved_kernel_gs_base);

    asm!(
        "ltr {0:x}",
        in(reg) TSS_SELECTOR,
        options(nostack, preserves_flags)
    );
}

/// Load the shared read-only IDT initialized by the BSP.
///
/// # Safety
/// Must only be called after `init_gdt_tss_idt_and_timer` has populated `IDT`.
pub unsafe fn load_shared_idt() {
    let idt = &*addr_of!(IDT);
    let idt_ptr = idt.pointer();
    asm!("lidt [{0}]", in(reg) &idt_ptr, options(readonly, nostack, preserves_flags));
}

unsafe fn init_shared_idt() {
    let idt = &mut *addr_of_mut!(IDT);
    let table = &*addr_of!(zero_exc_table);
    for (vec, &handler) in table.iter().enumerate() {
        let ist = if vec as u8 == DOUBLE_FAULT_VECTOR {
            DOUBLE_FAULT_IST_INDEX
        } else {
            0
        };
        idt.set_interrupt_gate(vec as u8, handler, KERNEL_CODE_SELECTOR, ist)
            .expect("IDT exception gate install failed");
    }

    idt.set_interrupt_gate(
        PAGE_FAULT_VECTOR,
        zero_pf_stub as *const () as u64,
        KERNEL_CODE_SELECTOR,
        0,
    )
    .expect("IDT #PF gate install failed");

    idt.set_interrupt_gate(
        TIMER_VECTOR,
        zero_timer_irq_stub as *const () as u64,
        KERNEL_CODE_SELECTOR,
        0,
    )
    .expect("IDT timer gate install failed");

    #[cfg(feature = "desktop")]
    idt.set_interrupt_gate(
        KEYBOARD_VECTOR,
        zero_keyboard_irq_stub as *const () as u64,
        KERNEL_CODE_SELECTOR,
        0,
    )
    .expect("IDT keyboard gate install failed");

    for vec in PIC1_OFFSET..=(PIC2_OFFSET + 7) {
        if vec == TIMER_VECTOR || vec == PIC1_OFFSET + 7 || vec == PIC2_OFFSET + 7 {
            continue;
        }
        #[cfg(feature = "desktop")]
        if vec == KEYBOARD_VECTOR {
            continue;
        }
        idt.set_interrupt_gate(
            vec,
            zero_noop_irq_stub as *const () as u64,
            KERNEL_CODE_SELECTOR,
            0,
        )
        .expect("IDT unused PIC gate install failed");
    }

    idt.set_interrupt_gate(
        PIC1_OFFSET + 7,
        zero_spurious_irq7_stub as *const () as u64,
        KERNEL_CODE_SELECTOR,
        0,
    )
    .expect("IDT spurious IRQ7 gate install failed");

    idt.set_interrupt_gate(
        PIC2_OFFSET + 7,
        zero_spurious_irq15_stub as *const () as u64,
        KERNEL_CODE_SELECTOR,
        0,
    )
    .expect("IDT spurious IRQ15 gate install failed");

    idt.set_interrupt_gate(
        TLB_SHOOTDOWN_VECTOR,
        zero_tlb_ipi_stub as *const () as u64,
        KERNEL_CODE_SELECTOR,
        0,
    )
    .expect("IDT TLB shootdown gate install failed");

    idt.set_interrupt_gate(
        LAPIC_TIMER_VECTOR,
        zero_lapic_timer_stub as *const () as u64,
        KERNEL_CODE_SELECTOR,
        0,
    )
    .expect("IDT LAPIC timer gate install failed");

    load_shared_idt();
}

pub fn init_gdt_tss_idt_and_timer() -> u64 {
    unsafe {
        asm!("cli", options(nomem, nostack));
        load_cpu_gdt_tss(0);
        init_shared_idt();
        remap_pic_and_unmask_timer();
        init_pit(TARGET_TIMER_HZ);
        TIMER_TICKS.store(0, Ordering::Relaxed);
        asm!("sti", options(nomem, nostack));

        while TIMER_TICKS.load(Ordering::Relaxed) < 3 {
            asm!("hlt", options(nomem, nostack));
        }

        asm!("cli", options(nomem, nostack));
    }
    TIMER_TICKS.load(Ordering::Relaxed)
}
