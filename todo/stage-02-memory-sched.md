# Tahap 2 — Memory & Scheduling
- [x] Fondasi `crates/pmm`: bitmap 4 KiB *physical frame allocator* (`no_std`, *unit tested*).
- [x] Integrasi `pmm` ke `zero-kernel` memakai `BootInfo.memory_map_addr` / `memory_map_entries` sambil mengamankan rentang kernel, stack, dan `BootInfo`.
- [x] Cetak ringkasan frame `usable`/`free` lewat serial + smoke-test `alloc_frame`/`free_frame` saat boot.
- [x] Fondasi `crates/vmm`: 4-level x86-64 `PageTable`, `map_4k`, `translate`, `unmap_4k` (`no_std`, *unit tested* + *non-destructive higher-half self-test* saat boot).
- [ ] Bangun pemetaan penuh (identity + higher-half + framebuffer/MMIO) lalu aktifkan `CR3` baru (serta perluas `MAX_KERNEL_VADDR` di `elf64`).
- [ ] *Preemptive scheduler* & timer (APIC/PIT) + uji matrix `-smp 1/2/4` dan RAM ≤ 1 GiB.
