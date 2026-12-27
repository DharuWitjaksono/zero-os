# ZERO OS — Stage 1–7 Documentation Index

Indeks ini menghubungkan ringkasan status dengan tracker teknis per tahap. **Master Blueprint v2.4** tetap menjadi dokumen arsitektur lintas tahap; untuk status GitHub yang volatil, periksa [repository status snapshot](../docs/REPO_STATUS_SNAPSHOT.md) dan verifikasi langsung terhadap `main`.

> **Aturan status:** `VALIDATED` hanya berlaku untuk cakupan yang benar-benar diuji. Item `DEFER` tidak boleh dianggap selesai hanya karena milestone induknya memiliki status `VALIDATED`.

| Tahap | Tracker / bukti utama | Status terverifikasi | Batas penting |
|---|---|---|---|
| **1 — Boot / RG-01** | [RG-01](../docs/research-gates/RG-01.md) | **VALIDATED** — UEFI/ELF64/BootInfo dan QEMU + OVMF 4 MB. | Gate RG-01 tervalidasi; bukan klaim seluruh boot/hardware matrix produk final. |
| **2 — Memory & scheduling** | [Stage 2](stage-02-memory-sched.md) | **VALIDATED** — PMM/VMM, paging, proteksi halaman, arch, scheduler. | Multi-core scheduler penuh tidak boleh diasumsikan selesai hanya dari AP bring-up/SMP self-test. |
| **3 — IPC & capability** | [Stage 3](stage-03-ipc-capability.md) | **VALIDATED** — cap, HIPC TLS `0x100`, dan minimal `sm`. | Tetap patuhi hak akses, bounds, dan batas kontrak yang tercatat pada tracker. |
| **4 — Storage & filesystem** | [Stage 4](stage-04-storage-fs.md) | **VALIDATED (read-only)** — ACPI, SHM, PCIe ECAM, AHCI dan filesystem lookup di QEMU. | Disk write, journaling, AML penuh, ACPI sleep, dan `ahci root_cluster < 2` tetap DEFER. |
| **5 — Network & drivers** | [Stage 5](stage-05-network-drivers.md) | **VALIDATED (Ring 0 / QEMU)** — VirtIO-net, ARP/ICMP, DHCPv4, TCP echo melalui `smoltcp`. | Bare-metal NIC, DNS/TLS, IOMMU, dan isolasi driver DMA di Ring 3 belum tervalidasi. |
| **6 — Display, shell & OOBE** | [Stage 6](stage-06-display-shell-oobe.md) | **VALIDATED (scope)** — bare-metal boot/OOBE `v0.6.1-baremetal`; host model 26/26. | Touch fisik, screen reader, hotplug, DPI fisik, dan retest bare-metal Rust 1.101.0 tetap belum selesai. |
| **7 — ABI & native apps** | [Stage 7](stage-07-native-apps.md) · [Stage 7d spec](../docs/stage-07d-native-apps-spec.md) | **VALIDATED (7a–7d; 4/4 apps)** — zero-monitor, zero-term, zero-settings, zero-filer RO. | Filer masih in-memory/read-only; pcid, IOMMU/DMA isolation, dan max_restarts failure-path tetap DEFER. |

## Aturan pemeliharaan tracker

1. Gunakan `[x]` hanya untuk pekerjaan yang benar-benar sudah ada pada `main` dan memiliki bukti sesuai jenis gate-nya.
2. Untuk pekerjaan yang hanya diuji pada host/QEMU, tulis batas pengujian tersebut; jangan menyebutnya tervalidasi bare-metal.
3. Pertahankan pekerjaan yang ditunda sebagai `[ ]` dengan alasan atau gate yang jelas.
4. Jangan menyalin nomor CI/head PR ke ringkasan permanen tanpa tanggal atau sumber; angka tersebut dapat berubah dan harus diverifikasi ulang.

## Tahap di luar indeks ini

Stage 8 dan seterusnya memiliki tracker terpisah di folder `todo/` serta spesifikasi di `docs/`. Indeks Stage 1–7 ini tidak menyatakan status tahap-tahap tersebut.
