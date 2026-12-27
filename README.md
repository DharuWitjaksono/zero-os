# ZERO OS

[![RG-01 Boot & CI](https://github.com/DharuWitjaksono/zero-os/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/DharuWitjaksono/zero-os/actions/workflows/ci.yml)

**ZERO OS** adalah microkernel OS **100% Rust** dan clean-room dengan model **B-HBAS**, berfokus pada x86-64 terlebih dahulu. Repository ini memisahkan kontrak kernel/systems ZERO OS dari jalur UI/UX AURORA OS.

Status di bawah merangkum capaian **Stage 1–7**. Label `VALIDATED` hanya berlaku untuk skenario dan bukti yang disebutkan; label tersebut tidak berarti seluruh target jangka panjang suatu tahap sudah selesai.

## Peta dokumentasi

- [Master Blueprint v2.4](docs/MASTER_BLUEPRINT_v2.4.md) — arsitektur dan peta tahapan 1–12.
- [DESIGN.md](DESIGN.md) — otoritas desain visual AURORA v0.6.
- [Modular backlog dan indeks tracker](todo/README.md) — status serta tautan dokumentasi per tahap.
- [Repository status snapshot](docs/REPO_STATUS_SNAPSHOT.md) — checkpoint bertanggal, bukan status live.
- [Repository administration SOP](docs/REPO_ADMINISTRATION.md) — aturan source-of-truth, CI/PR gate, snapshot, dan branch lifecycle.
- [Verification contract](docs/VERIFICATION_CONTRACT.md) — aturan interpretasi hasil verifikasi.
- [Visual evidence index](docs/evidence/README.md) — inventaris foto bukti, cakupan, dan aset visual yang belum tersedia.

## Prasyarat

- Rust toolchain melalui `rustup` dan [`rust-toolchain.toml`](rust-toolchain.toml).
- `qemu-system-x86_64`, OVMF 4 MB, `zstd`, dan `python3`.

## Verifikasi

Perintah utama yang digunakan dalam workflow:

```bash
cargo fmt --all -- --check
cargo test --locked --workspace --exclude uefi-loader --exclude zero-kernel
cargo clippy --locked --workspace --exclude uefi-loader --exclude zero-kernel -- -D warnings
cargo clippy --locked -p uefi-loader --target x86_64-unknown-uefi -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none -- -D warnings
cargo clippy --locked -p zero-kernel --target x86_64-unknown-none --features "qemu-debug-exit,test-panic" -- -D warnings
QEMU_CPUS=1 QEMU_MEM=1024M bash ./scripts/qemu-boot-test.sh
```

CI juga menjalankan matriks QEMU `-smp 1/2/4` dengan RAM `1024M/2048M`. Dependency licensing dan crate sources diperiksa melalui `cargo-deny` sesuai `deny.toml`.

## Status Stage 1–7

| Tahap | Ruang lingkup yang sudah dibuktikan | Status dan bukti |
|---|---|---|
| **1 — Boot / RG-01** | UEFI boot, validasi ELF64, handoff `BootInfo` (saat ini versi 3), serial marker, dan negative/panic boot test. | **VALIDATED** — QEMU + OVMF 4 MB; [CI run 50600584609](https://github.com/DharuWitjaksono/zero-os/actions/runs/50600584609). [Tracker RG-01](docs/research-gates/RG-01.md). |
| **2 — Memory & scheduling** | PMM/VMM, paging x86-64, `CR3`, proteksi `RX/RO+NX/RW+NX`, GDT/TSS/IDT, timer, scheduler, dan fondasi SMP. | **VALIDATED** — Ring 0/QEMU; [CI run 50608128534](https://github.com/DharuWitjaksono/zero-os/actions/runs/50608128534). [Tracker Stage 2](todo/stage-02-memory-sched.md). |
| **3 — IPC & capability** | Object–Handle–Rights, HIPC pada TLS `0x100`, dan minimal Service Manager (`sm`). | **VALIDATED** — Ring 0 self-test/QEMU; [CI run 50611060540](https://github.com/DharuWitjaksono/zero-os/actions/runs/50611060540). [Tracker Stage 3](todo/stage-03-ipc-capability.md). |
| **4 — Storage & filesystem** | Parser tabel ACPI, SHM 4 KiB, PCIe ECAM, AHCI DMA dan jalur filesystem **read-only** pada QEMU. | **VALIDATED (RO)** — [CI evidence 50611828602–50642746526](https://github.com/DharuWitjaksono/zero-os/actions). Disk write, power-loss safety, dan hardening `ahci root_cluster < 2` belum termasuk. [Tracker Stage 4](todo/stage-04-storage-fs.md). |
| **5 — Network & drivers** | VirtIO-net, ARP/ICMP, adapter `smoltcp`, DHCPv4, serta TCP handshake dan echo pada QEMU. Driver/network path masih berada di Ring 0. | **VALIDATED (Ring 0 / QEMU)** — [Tracker Stage 5](todo/stage-05-network-drivers.md). Bare-metal NIC, DNS/TLS, dan isolasi DMA dengan IOMMU belum tervalidasi. |
| **6 — Display, shell & OOBE** | `zero-compositor`, `zero-shell`, shell desktop, OOBE empat langkah, input PS/2, dan perpindahan workspace; boot USB bare-metal `minimal` serta `desktop-live`. | **VALIDATED (scope)** — `v0.6.1-baremetal` / `d20e874`. Host acceptance model **26/26**; perangkat touch, screen reader, hotplug, dan DPI fisik belum diuji. [Tracker Stage 6](todo/stage-06-display-shell-oobe.md). |
| **7 — ABI & native apps** | 7a `zero-abi`; 7b lifecycle `sm`; 7c Rights/SHM/SyscallNumber; 7d `zero-monitor`, `zero-term`, `zero-settings`, dan `zero-filer` read-only. | **VALIDATED (7a–7d; 4/4 apps)** — runtime self-test QEMU. `zero-filer` memakai in-memory fixture; FAT32/AHCI/SHM integration dan write belum termasuk. [Tracker Stage 7](todo/stage-07-native-apps.md) · [Stage 7d specification](docs/stage-07d-native-apps-spec.md). |

### Batas validasi yang masih berlaku

- **Storage:** Stage 4 dan `zero-filer` Stage 7d tetap read-only. Jangan menyimpulkan operasi write atau integrasi penuh FAT/AHCI sudah selesai.
- **Network:** hasil Stage 5 adalah bukti QEMU/Ring 0, bukan bukti driver NIC bare-metal atau DMA aman di Ring 3. IOMMU Stage 9 tetap menjadi gate.
- **Display:** Stage 6 tervalidasi pada boot/OOBE scope yang disebutkan. Touch fisik, screen reader, hotplug, dan DPI fisik tetap `NOT TESTED`; detailnya ada di tracker Stage 6.
- **Native apps:** 4/4 aplikasi lolos self-test pada scope QEMU yang dicatat. Pemisahan PCI (`pcid`), jalur `sm` restart-failure `max_restarts → Failed`, dan migrasi driver DMA tetap `DEFER`.

## Bare-metal visual evidence

Empat foto di bawah adalah aset visual yang saat ini tersimpan di repository. Foto ini mendokumentasikan diagnostik kernel dan closeout OOBE/bare-metal, bukan screenshot lengkap seluruh fitur Stage 1–7. Rincian cakupan serta aset yang belum tersedia ada di [indeks visual](docs/evidence/README.md).

| Evidence | Commit | Keterangan |
|---|---|---|
| ![#GP diagnostic dump](docs/evidence/01-gp-diag-874a7c2.jpg) | `874a7c2` | Foto diagnostik exception saat investigasi GDT/STAR; ini rekaman debugging, bukan bukti boot sukses. |
| ![09 MINIMAL OK](docs/evidence/04-minimal-ok-1907aea.jpg) | `1907aea` | Foto marker `09 MINIMAL OK` setelah koreksi `IA32_STAR`. |
| ![Desktop OOBE initial state](docs/evidence/02-desktop-oobe-left.jpg) | `f4867c3` | Foto monitor yang mendokumentasikan state awal progress OOBE. |
| ![Desktop OOBE later state](docs/evidence/03-desktop-oobe-right.jpg) | `f4867c3` | Foto monitor yang mendokumentasikan progress OOBE setelah input PS/2. |

**Catatan visual:** foto OOBE adalah foto layar, bukan framebuffer screenshot langsung; sudut pengambilan dan pantulan membatasi keterbacaan. Video closeout yang disebut dalam catatan historis tidak disimpan di repository. Tidak ada foto Stage 1–5 atau Stage 7 yang saat ini tersedia sebagai artefak repository; validasi tahap-tahap tersebut ditunjukkan melalui test, serial log, dan CI.

## License

MIT — see [LICENSE](LICENSE).
