# Stage 2 — Memory & Scheduling
- [x] `crates/pmm` foundation: 4 KiB bitmap physical frame allocator (`no_std`, unit tested).
- [x] Wire `pmm` into `zero-kernel` using `BootInfo.memory_map_addr` / `memory_map_entries` while reserving kernel, stack, and `BootInfo` ranges.
- [x] Print `usable`/`free` frame summary over serial + run `alloc_frame`/`free_frame` boot smoke test.
- [x] `crates/vmm` foundation: 4-level x86-64 `PageTable`, `map_4k`, `map_2m`, `translate`, `translate_entry`, `unmap_4k` (`no_std`, unit tested).
- [x] Map full 4 GiB identity map + 4 GiB higher-half direct map (including framebuffer & MMIO), switch `CR3`, and verify higher-half alias reads (CI run `50605435034`).
- [x] Enable `EFER.NXE` & `CR0.WP`, then tighten kernel page permissions (`RX` text, `RO+NX` rodata, `RW+NX` data/bss) (CI run `50606163447`).
- [x] `crates/arch` foundation + GDT/TSS (IST1 double fault) + IDT (32 exceptions) + remap 8259A PIC & PIT timer IRQ0 + boot self-test `timer_ticks>=3` (CI run `50607009759`).
- [x] `crates/sched` round-robin foundation + context switch (`zero_context_switch`) + 2-task boot self-test & `-smp 1/2/4` matrix (CI run `50608128534`).
