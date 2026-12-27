# ZERO OS — Visual Evidence Index

**Repository snapshot checked:** `main @ 36065bf15400e0cdf4114b570ed6c96f755b21de` (27 December 2026).

This index lists only image files that are actually present in the repository tree. It distinguishes captured implementation evidence from proposed design references. A filename mentioned by a specification is not proof that an asset exists.

## Image inventory

| File | Type | What it documents | Evidence limit |
|---|---|---|---|
| [01-gp-diag-874a7c2.jpg](01-gp-diag-874a7c2.jpg) | Monitor photo | Kernel exception diagnostic used during GDT/STAR investigation. | Diagnostic/failure state; not a successful boot proof. |
| [04-minimal-ok-1907aea.jpg](04-minimal-ok-1907aea.jpg) | Monitor photo | Visible `09 MINIMAL OK` marker after the `IA32_STAR` selector correction. | A captured screen marker; consult the associated CI/serial evidence for full test context. |
| [02-desktop-oobe-left.jpg](02-desktop-oobe-left.jpg) | Monitor photo | Earlier OOBE progress-strip state. | Camera photo with limited text/UI detail; not a direct framebuffer export. |
| [03-desktop-oobe-right.jpg](03-desktop-oobe-right.jpg) | Monitor photo | Later OOBE progress-strip state after PS/2 input. | Camera photo with limited text/UI detail; not a direct framebuffer export. |

All four files are historical images associated with the bare-metal engineering closeout around Stage 6. The two OOBE photographs show only the progress strip and do not represent a complete desktop screenshot. The exception image is retained as debugging history, not as a success screenshot.

## Coverage by stage

| Stage | Photo/screenshot artifact in repository | Primary evidence currently used |
|---|---|---|
| 1 — Boot / RG-01 | None | QEMU + OVMF CI, serial logs, ELF64 negative tests. |
| 2 — Memory & scheduling | None | Unit tests, QEMU boot/self-tests, CI matrix. |
| 3 — IPC & capability | None | Unit tests and Ring 0 self-test serial evidence. |
| 4 — Storage & filesystem | None | QEMU ACPI/PCI/AHCI read-only self-tests and CI. |
| 5 — Network & drivers | None | QEMU VirtIO-net, ARP/ICMP, DHCPv4 and TCP test output/CI. |
| 6 — Display, shell & OOBE | Four monitor photographs listed above | Host acceptance models and bare-metal boot/OOBE evidence; photos are partial visual corroboration only. |
| 7 — ABI & native apps | None | ABI/lifecycle tests and four native-app QEMU runtime self-tests. |

“None” means no corresponding image asset is committed in the repository tree checked for this index. It does not mean that no test evidence exists.

## Referenced but absent design mockups

The historical Workspace Overview v1.3 design documents list PNG validation boards and matching SVG sources:

- `AURORA_Keyboard_Focus_Validation.png`
- `AURORA_Touch_Interaction_Validation.png`
- `AURORA_Multi_Monitor_Workspace_Validation.png`
- `AURORA_Display_Scaling_Context_Anchor.png`
- `AURORA_Keyboard_Touch_MultiMonitor_Validation_Board.png`
- Matching editable SVG files

These files are **not present** in the inspected repository tree. The associated specification describes them as static design mockups, not runtime captures. Until source files are added and reviewed, do not link them as existing repository assets or use them as proof of implemented behavior.

## Evidence handling rules

1. Do not fabricate, AI-generate, redraw, or retouch an image and label it as an actual runtime capture.
2. Label photographs of a monitor as photographs; do not describe them as direct framebuffer screenshots.
3. Pair each new capture with stage, commit, test scenario, capture date, and (where relevant) source-video or file SHA-256.
4. Keep design mockups separate from runtime evidence and mark proposed/unvalidated interactions explicitly.
5. When an image is unavailable, link the real test/serial/CI evidence instead of inserting a placeholder that could be mistaken for a capture.
