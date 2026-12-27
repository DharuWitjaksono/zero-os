# Stage 6 — Display, Shell & OOBE

**Status:** **VALIDATED (limited scope)** — bare-metal USB boot for `minimal` and `desktop-live`, interactive four-step OOBE, desktop entry, and workspace switching on `v0.6.1-baremetal` (`d20e874`). Host acceptance models cover **26/26** cases. This does not mean all physical UX/accessibility cases are validated.

## Delivered and validated

- [x] Keep `minimal` and `desktop` boot profiles separate.
- [x] Add `zero-compositor` and `zero-shell` foundations and integrate the desktop shell with the GOP framebuffer.
- [x] Implement the four-step OOBE state model and render its desktop card.
- [x] Implement PS/2 Set 1 decoding and the desktop IRQ1 input path used by the interactive OOBE.
- [x] Implement workspace/snap/Quick Settings state models and the keyboard interaction model.
- [x] Complete host acceptance-model coverage: 26/26 cases across keyboard, touch, accessibility, multi-monitor, and DPI model categories.
- [x] Pass the `v0.6.1-baremetal` USB boot gate on the MSI test system for `minimal` and `desktop-live`, including OOBE completion and Workspace 1 → 3 switching.

## Not tested / deferred

- [ ] Physical touch hardware (`TC-01..07`) — host models only.
- [ ] Real screen-reader output / assistive-technology integration (`AX-01..03`) — host models only.
- [ ] Physical multi-monitor hotplug and DPI rasterization (`MM-01..04`, `DPI-01..04`) — host models only.
- [ ] Re-test the bare-metal USB path on the currently pinned Rust `1.101.0` toolchain; the recorded `v0.6.1-baremetal` proof used Rust `1.83.0`.
- [ ] Preserve the exact bare-metal `04d TMR` tick count as **UNKNOWN**; no serial evidence was available for that measurement.

**Explicitly skipped:** bare-metal AHCI testing, to avoid writes or other risk to the Windows system disk. QEMU AHCI coverage remains read-only as recorded in Stage 4.

## Visual evidence

- [Evidence index](../docs/evidence/README.md) — inventaris empat foto yang benar-benar tersimpan pada repository.
- Foto OOBE `02-desktop-oobe-left.jpg` dan `03-desktop-oobe-right.jpg` adalah foto monitor untuk dua state progress; kualitasnya terbatas dan keduanya bukan clean framebuffer exports.
- Tidak ada screenshot runtime desktop lengkap, Workspace Overview, Settings, atau aplikasi Stage 7 dalam direktori evidence saat ini.
- PNG/SVG mockup yang disebut dalam spesifikasi Workspace Overview v1.3 tidak tersedia dalam tree repository yang diperiksa. Spesifikasi menyatakan mockup tersebut sebagai visual statis/proposed, bukan bukti runtime; jangan membuat klaim visual dari nama file yang belum ada.

## Design authority

- [`DESIGN.md`](../DESIGN.md) is the current visual authority for **AURORA v0.6**.
- [Stage 6 UI/OOBE interaction specification](../docs/design/aurora-v1.3/STAGE-06-ui-oobe.md) is a detailed historical interaction reference. It does not override the current `DESIGN.md` visual authority.
- [AURORA Workspace Overview interaction specification](../docs/design/aurora-v1.3/AURORA_Workspace_Overview_Interaction_Spec_v1.3.md) remains a design reference; hardware/runtime cases listed above remain untested until separately evidenced.
