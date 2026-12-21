# ZERO OS

**ZERO OS** is a 100% Rust, clean-room microkernel OS (**Blueprint v0.5.2**). Core architecture and the **Stage 8 Compatibility Layer** strategy are **LOCKED**.

## Local Prerequisites
- Rust toolchain (`rustup` picks up `rust-toolchain.toml`, pinned to `1.83.0`)
- `qemu-system-x86_64`, `ovmf` (4MB), `zstd`, and `python3`

## Verification Suite
```bash
cargo fmt --all -- --check
cargo test --locked --workspace --exclude uefi-loader --exclude zero-kernel
cargo clippy --locked --workspace --exclude uefi-loader --exclude zero-kernel -- -D warnings
cargo clippy --locked -p uefi-loader --target x86_64-unknown-uefi -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,test-panic" -- -D warnings
QEMU_CPUS=1 QEMU_MEM=1024M bash ./scripts/qemu-boot-test.sh
```

Dependency licensing and crate sources are locked via `deny.toml` (`cargo deny check licenses sources`).

## Stage Status (CI-Verified)

| Stage | Scope | Status |
| --- | --- | --- |
| Stage 1 (`RG-01`) | UEFI bootloader, ELF64 loader, `BootInfo` handoff, `isa-debug-exit`, negative tests | **VALIDATED on QEMU + OVMF 4MB** (run `50600584609`, 7/7) |
| Stage 2 | `pmm`, `vmm` (4 GiB identity + higher-half + `CR3`), `EFER.NXE`/`CR0.WP` (`RX`/`RO+NX`/`RW+NX`), `arch` (GDT/TSS/IDT/PIC/PIT), round-robin `sched` | **VALIDATED (Ring 0) on QEMU** (run `50608128534`, 7/7) — AP bring-up (run `50655252765`) & TLB shootdown IPI (run `50699324713`) validated |
| Stage 3 | `cap` (Object–Handle–Rights), `hipc` TLS `0x100`, minimal `sm` | **VALIDATED (Ring 0 self-test) on QEMU** (run `50611060540`, 7/7) |
| Stage 4 | Static `acpi` (`RSDP`/`XSDT`/`MADT`/`MCFG`/`FADT`), 4 KiB `shm` VMO, `pci` ECAM Bus 0 (`00:1f.2` `0x8086:0x2922`), read-only `ahci` DMA `0x25` + MBR/BPB + `EFI` root dir lookup | **VALIDATED on QEMU** (runs `50611828602`, `50636377016`, `50639764977`, `50641918570`, `50642746526`, 7/7) — *read-only FAT16/FAT32; disk writes not implemented* |
| Ring 3 Isolation (Initial) | GDT DPL=3 (`0x2B`/`0x33`), `IA32_STAR`/`LSTAR`/`FMASK`, `syscall`/`sysretq` (`0xa5a5`), isolated `PML4[1]`, `#PF` vec=14 `err=0x5` kernel-read denied by MMU | **VALIDATED on QEMU** (run `50643619734`, 7/7) — *per-process `CR3` pending* |
| GOP Framebuffer Fallback | Volatile MMIO linear framebuffer writer (`fb.rs`) for bare-metal boot & panic banners | **VALIDATED on QEMU** (run `50644879491`, 7/7) |
| Security Hardening | Canonical/user-range `sysretq` & pointer checks (`USER_MIN_VA`, `bad_ptr_reject=3`), VMM non-canonical & supervisor-subtree escalation checks, higher-half W^X, AHCI timeout propagation | **VALIDATED on QEMU** (run `50646718152`, 7/7) |
| SMP Prep | `crates/sync` (`Spinlock<T>` wrapping `PMM`), `PerCpu` via `IA32_GS_BASE`/`IA32_KERNEL_GS_BASE` (`gs:[0]`) | **VALIDATED (BSP) on QEMU** (run `50647598004`, 7/7) |
| xAPIC & MADT APIC IDs | `crates/lapic` (volatile MMIO xAPIC), MADT `local_apic_ids` + `io_apic_addr`, BSP `LAPIC` enable | **VALIDATED on QEMU** (run `50648691384`, 7/7) |
| SMP Multi-Core | 16→32→64-bit AP trampoline (`0x8000`, executable leaf), `INIT-SIPI-SIPI`, per-AP `PerCpu`/`LAPIC`, cross-core `AtomicU64` + `Spinlock` contention (`online=4 atomic_cnt=4000 lock_cnt=4000`) | **VALIDATED on QEMU (`-smp 1/2/4`)** (run `50655252765`, 7/7) — *APs park after self-test; multi-core scheduler pending* |
| Per-CPU `swapgs` Syscall & AHCI Poll Hints | `zero_syscall_entry` switched from global `static mut` to `PerCpu` via `swapgs` + `gs:[16]`/`gs:[24]` (with compile-time `offset_of!` asserts); `spin_loop()` added to `read_sector_ro` poll loops | **VALIDATED on QEMU (`-smp 1/2/4`)** (runs `50665978158`, `50666570546`, 7/7) |
| Ring 3 Negative Syscalls & Per-Process Prep | Negative `syscall` `nr=3` pointer checks invoked from Ring 3 stub (CPL=3); `vmm::clone_kernel_pml4` (with same-src/dst guard) & `lapic` fixed-vector IPI helpers; AP trampoline `0x8000` locked `RO+NX` + `invlpg` after `bring_up_aps` | **VALIDATED on QEMU (`-smp 1/2/4`)** (runs `50670454657`, `50670569741`, `50671636016`, 7/7) |
| Stage 5 — VirtIO-net, ARP, ICMP, `smoltcp`, DHCPv4 & TCP | `crates/virtio-net` legacy PCI I/O BAR0 probe (`00:02.0` `0x1AF4:0x1000`, `mac=52:54:00:12:34:56`), PCI `enable_bus_master`, volatile/fenced RX/TX `LegacyVirtQueue` (`Q=256`, 2048B TX/RX buffers), raw ARP (`gw_mac=52:55:0a:00:02:02`) & ICMP Echo (`icmp_gw=10.0.2.2`), plus `smoltcp =0.12.0` `no_std` `VirtioNetDevice` (`phy::Device` with scratch buffers) driving live ARP/IPv4/ICMPv4 Echo (`smoltcp=ok smoltcp_icmp=ok`), DHCPv4 lease (`dhcp=10.0.2.15 dhcp_gw=10.0.2.2`), and TCP 3-way handshake + echo (`smoltcp_tcp=ok` via QEMU `guestfwd=tcp:10.0.2.100:7777-cmd:cat`; `0BSD` allowed in `deny.toml`) | **VALIDATED on QEMU (`-smp 1/2/4`)** (runs `50671785821`, `50673108408`, `50674115702`, `50675628362`, `50676500941`, `50678276953`, `50680181935`, 7/7) — *identity-map `< 4 GiB` DMA assumption; IOMMU required for user-space driver; bare-metal NICs/DNS/TLS pending* |
| Stage 6 PR 1 — Dual-Process Ring 3 `CR3` Isolation | Two distinct PML4 tables cloned via `vmm::clone_kernel_pml4` (`cr3_a=0x113000 cr3_b=0x114000`), `SYS_EXIT` (`nr=4`), Process B reads private page (`b_read=ok`), Process A reading B's unmapped VA faults `#PF` (`a_read_b=denied pf_vec=14 pf_err=0x4`), B's memory remains intact (`b_intact=true ok`) | **VALIDATED (BSP) on QEMU (`-smp 1/2/4`)** (run `50696994870`, 7/7) |
| Stage 6 PR 2 — Per-CPU `TSS`/`GDT`/Stacks & Exception Diagnostics | Split `EXC_NO_ERR_STUB` / `EXC_ERR_STUB` printing `vector`/`err`/`rip` (plus `cr2` on `#PF`); per-CPU `TSS_LIST`, `GDT_LIST`, `DOUBLE_FAULT_STACKS`, `SYSCALL_KSTACKS`, `RING3_TRAP_KSTACKS`, and `PerCpu` `gs:[40]`/`gs:[48]` resume frame; `IA32_GS_BASE`/`IA32_KERNEL_GS_BASE` preserved across `mov gs, ax`; shared read-only `IDT` loaded per AP | **VALIDATED on QEMU (`-smp 1/2/4`)** (run `50698253597`, 7/7) |
| Stage 6 PR 3 — TLB Shootdown IPI & LAPIC Periodic Timer | `lapic` periodic timer helpers (`REG_LVT_TIMER`, `REG_TIMER_INIT`, `REG_TIMER_CUR`, `REG_TIMER_DIV`, `start_periodic_timer`, `stop_timer`); vectors `0x40` (`TLB_SHOOTDOWN_VECTOR`: `invlpg` + ack + EOI) & `0x41` (`LAPIC_TIMER_VECTOR`: tick + EOI); AP idle loop enabled (`sti; hlt`); `TLB_LAPIC: tlb_acks=3 expected=3 lapic_ticks=3 ok` after locking `0x8000` `RO+NX` | **VALIDATED on QEMU (`-smp 1/2/4`)** (run `50699324713`, 7/7) — *IOAPIC routing & multi-core preemptive scheduling pending* |
| Stage 6 Hardening — IRQ Stack Alignment & Symmetric `swapgs` | Cleared `IA32_KERNEL_GS_BASE` before `swapgs` + `iretq` in `zero_ring3_launch` so Ring 3 executes with `IA32_GS_BASE = 0`; added symmetric CPL=3 `cs & 3` `swapgs` checks in `zero_pf_stub`, `zero_timer_irq_stub`, `zero_tlb_ipi_stub`, and `zero_lapic_timer_stub`; added `sub rsp, 8` / `add rsp, 8` for 16-byte System V AMD64 ABI alignment in all three IRQ stubs | **VALIDATED on QEMU (`-smp 1/2/4`)** (`0466f4b`, run `50701271907`, 7/7) |
| Stage 6 Hardening — TLB Shootdown Serialization | Added `TLB_SHOOTDOWN_LOCK` (`sync::Spinlock<()>`, never acquired inside `zero_tlb_ipi_handler`) and `TlbShootdownError` (`LapicNotInitialized`, `IpiFailed`, `Timeout`); changed `trigger_tlb_shootdown` to return `Result<u64, TlbShootdownError>` with `.expect(...)` at caller | **VALIDATED on QEMU (`-smp 1/2/4`)** (`a5e6e53`, run `50702645061`, 7/7) |
| Stage 6 Display & Shell Foundation (`desktop` vs `minimal`) | Added `no_std` workspace crates `zero-compositor` (`Color`, `Rect`, `PixelSink`, fixed-capacity `Compositor`, 2/2 host tests) and `zero-shell` (`ShellTheme`, `DisplayRect`, `ShellState`, B1 Flat Top Workspace Strip, `Context Anchor`, 4/4 host tests); added optional `desktop` & `minimal` Cargo features in `zero-kernel` | **VALIDATED on QEMU (`-smp 1/2/4`)** (`bed157b`, run `50704813008`, 7/7) — *`DESIGN.md` Visual Lock, `fb.rs` integration, OOBE & acceptance matrix pending* |
| Stage 6 PR 4 — Dynamic Ring 3 `IF=1` (`RFLAGS=0x202`) Preemption Proof | Parameterized `zero_ring3_launch` with `user_rflags` (`r8`); added `SYS_GET_RING3_IRQ_COUNT` (`nr=5`), `write_user_irq_wait_stub`, `run_ring3_irq_probe`, and `LAPIC_TIMER_FROM_RING3` tracking on `cs & 3 != 0` in `zero_lapic_timer_stub`; verified `RING3_IRQ: from_cpl3=1 exit_clean=true ok`; fixed `pmm` `.bss` doc comment (`256 KiB`) | **VALIDATED on QEMU (`-smp 1/2/4`)** (`2d051a1`, run `50749615239`, 7/7) |
| Stage 6 — AURORA v1.3 Visual Lock & UI/OOBE Spec | Added `DESIGN.md` locking **Warm Neutral / Terracotta / Sage** palette family (exact hex values `PROVISIONAL` pending committed `.svg` sources; supersedes `#172235`/`#F4F6FA`/`#3979C9`/`#8B7AD1`), `docs/design/aurora-v1.3/STAGE-06-ui-oobe.md` (`desktop` vs `minimal`, 4-step OOBE, Quick Settings boundary, Snap Layouts, no default Move Window chord — `Shift+F10` only), and synced `todo/stage-06-display-shell-oobe.md` | **VALIDATED (CI)** (`012d2a0`, run `50751305894`, 7/7) |
| Stage 6 Hardening — SMP `MAX_CPUS` Bounds Guard | Added `next_cpu_id >= percpu::MAX_CPUS` guard in `smp::bring_up_aps` preventing `AP_STACKS` OOB if `bsp_apic_id` is absent from the first 8 MADT entries | **VALIDATED on QEMU (`-smp 1/2/4`)** (`0426f5e`, run `50751539906`, 7/7) |
| Stage 6 — GOP `pixel_format` Swizzle & `desktop` Shell Wiring | Bumped `BOOT_INFO_VERSION` `2 → 3` with `PixelFormat` (`Unknown`/`Bgrx`/`Rgbx`) populated in `uefi-loader`; `fb::init` fails closed on `Unknown` and swizzles R/B on `Rgbx`; added `FbPixelSink` (`zero_compositor::PixelSink`) and `paint_desktop_shell()` under `desktop` feature | **VALIDATED on QEMU (`-smp 1/2/4`)** (`900380d`, run `50752502057`, 7/7) |
| Stage 6 — CI `desktop` Feature Clippy & QEMU Smoke Boot | Added `clippy --features "qemu-debug-exit,desktop"` (`95c3e6e`, run `50753249288`, 7/7) and `RUN_DESKTOP_SMOKE=1` `boot_desktop` QEMU scenario on `(1, 1024M)`; verified `DESKTOP: compositor=ok shell=ok palette=warm_neutral ok` on `1280x800` GOP framebuffer | **VALIDATED on QEMU** (`d74611b`, run `50754445509`, 7/7) — *OOBE, acceptance matrix & bare-metal USB gate pending* |
| Stage 6 Hardening — `sm` Process Handle & `hipc` Tail Zeroing | Required `ObjectKind::Process` handle on `sm` register/unregister and zeroed unused `hipc` message tail bytes | **VALIDATED (CI)** (`79ff05d`, run `50756733893`, `completed / success`) |

## License
MIT — see [`LICENSE`](LICENSE).
