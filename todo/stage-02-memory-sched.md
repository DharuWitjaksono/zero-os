# Tahap 2 — Memory & Scheduling
- [x] Fondasi `crates/pmm`: bitmap 4 KiB *physical frame allocator* (`no_std`, *unit tested*).
- [x] Integrasi `pmm` ke `zero-kernel` memakai `BootInfo.memory_map_addr` / `memory_map_entries` sambil mengamankan rentang kernel, stack, dan `BootInfo`.
- [x] Cetak ringkasan frame `usable`/`free` lewat serial + smoke-test `alloc_frame`/`free_frame` saat boot.
- [x] Fondasi `crates/vmm`: 4-level x86-64 `PageTable`, `map_4k`, `map_2m`, `translate`, `unmap_4k` (`no_std`, *unit tested*).
- [ ] Pemetaan penuh 4 GiB *identity map* + 4 GiB *higher-half direct map* (termasuk framebuffer & MMIO) + aktivasi `CR3` baru dan verifikasi baca alias *higher-half* (menunggu CI hijau).
- [ ] Aktifkan `EFER.NXE` & perketat hak halaman kernel (`RX` text, `RO` rodata, `RW+NX` data/bss) serta perluas `MAX_KERNEL_VADDR` di `elf64`.
- [ ] *Preemptive scheduler* & timer (APIC/PIT) + uji matrix `-smp 1/2/4` dan RAM ≤ 1 GiB.
