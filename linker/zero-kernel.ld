ENTRY(_start)

/* RG-01: Identity-mapped 2 MiB base agar bootloader UEFI dapat langsung
   melakukan jump sebelum page table higher-half disiapkan di M1/M2. */
KERNEL_BASE = 0x200000;

SECTIONS
{
    . = KERNEL_BASE;

    .text : ALIGN(4096) {
        *(.text .text.*)
    }

    .rodata : ALIGN(4096) {
        *(.rodata .rodata.*)
    }

    .data : ALIGN(4096) {
        *(.data .data.*)
    }

    .bss : ALIGN(4096) {
        *(.bss .bss.*)
        *(COMMON)
    }

    /DISCARD/ : {
        *(.eh_frame*)
        *(.note*)
        *(.comment*)
    }
}
