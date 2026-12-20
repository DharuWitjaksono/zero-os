# Tahap 2 — Memory & Scheduling
- [x] Fondasi `crates/pmm`: bitmap 4 KiB *physical frame allocator* (`no_std`, *unit tested*).
- [x] Integrasi `pmm` ke `zero-kernel` memakai `BootInfo.memory_map_addr` / `memory_map_entries` sambil mengamankan rentang kernel, stack, dan `BootInfo`.
- [x] Cetak ringkasan frame `usable`/`free` lewat serial + smoke-test `alloc_frame`/`free_frame` saat boot.
- [x] Fondasi `crates/vmm`: 4-level x86-64 `PageTable`, `map_4k`, `map_2m`, `translate`, `translate_entry`, `unmap_4k` (`no_std`, *unit tested*).
- [x] Pemetaan penuh 4 GiB *identity map* + 4 GiB *higher-half direct map* (termasuk framebuffer & MMIO) + aktivasi `CR3` baru dan verifikasi baca alias *higher-half* (CI run `50605435034`).
- [x] Aktifkan `EFER.NXE` & `CR0.WP`, lalu perketat hak akses halaman kernel (`RX` text, `RO+NX` rodata, `RW+NX` data/bss) (CI run `50606163447`).
- [x] Fondasi `crates/arch` + GDT/TSS (IST1 double fault) + IDT (32 exceptions) + remap 8259A PIC & PIT timer IRQ0 + boot self-test `timer_ticks>=3` (CI run `50607009759`).
- [x] Fondasi `crates/sched` *round-robin* + *context switch* (`zero_context_switch`) + self-test boot 2 task & matrix `-smp 1/2/4` (CI run `50608128534`).
