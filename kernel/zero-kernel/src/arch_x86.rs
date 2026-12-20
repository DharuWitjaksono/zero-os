use crate::serial;
use arch::{
    Gdt64, Idt64, Tss64, DOUBLE_FAULT_IST_INDEX, DOUBLE_FAULT_VECTOR, KERNEL_CODE_SELECTOR,
    KERNEL_DATA_SELECTOR, PAGE_FAULT_VECTOR, PIC1_OFFSET, PIC2_OFFSET, TIMER_VECTOR, TSS_SELECTOR,
};
use core::arch::{asm, global_asm};
use core::fmt::Write;
use core::mem::size_of;
use core::ptr::{addr_of, addr_of_mut};
use core::sync::atomic::{AtomicU64, Ordering};

const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;
const PIC_EOI: u8 = 0x20;

const PIT_CMD: u16 = 0x43;
const PIT_CH0_DATA: u16 = 0x40;

const DOUBLE_FAULT_STACK_SIZE: usize = 16 * 1024;
const TARGET_TIMER_HZ: u32 = 100;

#[repr(C, align(16))]
struct AlignedStack([u8; DOUBLE_FAULT_STACK_SIZE]);

static mut DOUBLE_FAULT_STACK: AlignedStack = AlignedStack([0; DOUBLE_FAULT_STACK_SIZE]);
static mut TSS: Tss64 = Tss64::new();
static mut GDT: Gdt64 = Gdt64::new();
static mut IDT: Idt64 = Idt64::new();

static TIMER_TICKS: AtomicU64 = AtomicU64::new(0);

extern "C" {
    static zero_exc_table: [u64; 32];
    fn zero_timer_irq_stub();
    fn zero_pf_stub();
}

global_asm!(
    r#"
.macro EXC_STUB vec
.global zero_exc_stub_\vec
zero_exc_stub_\vec:
    cli
    mov rdi, \vec
    and rsp, -16
    call zero_exception_handler
.endm

EXC_STUB 0
EXC_STUB 1
EXC_STUB 2
EXC_STUB 3
EXC_STUB 4
EXC_STUB 5
EXC_STUB 6
EXC_STUB 7
EXC_STUB 8
EXC_STUB 9
EXC_STUB 10
EXC_STUB 11
EXC_STUB 12
EXC_STUB 13
EXC_STUB 14
EXC_STUB 15
EXC_STUB 16
EXC_STUB 17
EXC_STUB 18
EXC_STUB 19
EXC_STUB 20
EXC_STUB 21
EXC_STUB 22
EXC_STUB 23
EXC_STUB 24
EXC_STUB 25
EXC_STUB 26
EXC_STUB 27
EXC_STUB 28
EXC_STUB 29
EXC_STUB 30
EXC_STUB 31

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
    call zero_timer_irq_handler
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
    mov rdi, [rsp]
    mov rsi, cr2
    and rsp, -16
    call zero_pf_handler
"#
);

#[inline]
unsafe fn outb(port: u16, val: u8) {
    asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

#[inline]
unsafe fn io_wait() {
    outb(0x80, 0);
}

#[no_mangle]
extern "sysv64" fn zero_exception_handler(vector: u64) -> ! {
    let _ = writeln!(serial::SerialPort, "CPU_EXCEPTION: vector={}", vector);
    #[cfg(feature = "qemu-debug-exit")]
    crate::qemu_exit(0x11);
    crate::halt_loop();
}

#[no_mangle]
extern "sysv64" fn zero_pf_handler(err_code: u64, cr2: u64) -> ! {
    let _ = crate::ring3_test::handle_expected_page_fault(err_code, cr2);
    let _ = writeln!(
        serial::SerialPort,
        "CPU_EXCEPTION: vector=14 err=0x{:x} cr2=0x{:x}",
        err_code,
        cr2
    );
    #[cfg(feature = "qemu-debug-exit")]
    crate::qemu_exit(0x11);
    crate::halt_loop();
}

pub unsafe fn set_tss_rsp0(rsp0: u64) {
    let tss = &mut *addr_of_mut!(TSS);
    tss.rsp[0] = rsp0;
}

#[no_mangle]
extern "sysv64" fn zero_timer_irq_handler() {
    TIMER_TICKS.fetch_add(1, Ordering::Relaxed);
    unsafe {
        outb(PIC1_CMD, PIC_EOI);
    }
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

unsafe fn load_gdt_and_tss() {
    let df_stack_top = (addr_of!(DOUBLE_FAULT_STACK.0) as u64) + DOUBLE_FAULT_STACK_SIZE as u64;
    let tss = &mut *addr_of_mut!(TSS);
    tss.ist[0] = df_stack_top;

    let gdt = &mut *addr_of_mut!(GDT);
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

    asm!(
        "ltr {0:x}",
        in(reg) TSS_SELECTOR,
        options(nostack, preserves_flags)
    );
}

unsafe fn load_idt() {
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

    let idt_ptr = idt.pointer();
    asm!("lidt [{0}]", in(reg) &idt_ptr, options(readonly, nostack, preserves_flags));
}

pub fn init_gdt_tss_idt_and_timer() -> u64 {
    unsafe {
        asm!("cli", options(nomem, nostack));
        load_gdt_and_tss();
        load_idt();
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
