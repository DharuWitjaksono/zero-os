# ZERO OS Visual Evidence Index

**Repository baseline checked:** main at 5ba5c163f4a7c0427a466cd92aa3e557a70f8ced (28 December 2026).

This index lists image files that are actually present in the repository tree. It distinguishes captured implementation evidence from proposed design references. A filename mentioned by a specification is not proof that an asset exists.

## Committed image inventory

| File | Type | What it documents | Evidence limit |
|---|---|---|---|
| [01-gp-diag-874a7c2.jpg](01-gp-diag-874a7c2.jpg) | Monitor photograph | Kernel exception diagnostic used during GDT/STAR investigation. | Diagnostic/failure state; not a successful boot proof. |
| [04-minimal-ok-1907aea.jpg](04-minimal-ok-1907aea.jpg) | Monitor photograph | Visible 09 MINIMAL OK marker after the IA32_STAR selector correction. | A captured screen marker; consult associated CI/serial evidence for full context. |
| [02-desktop-oobe-left.jpg](02-desktop-oobe-left.jpg) | Monitor photograph | Earlier OOBE progress-strip state. | Camera photograph with limited UI detail; not a direct framebuffer export. |
| [03-desktop-oobe-right.jpg](03-desktop-oobe-right.jpg) | Monitor photograph | Later OOBE progress-strip state after PS/2 input. | Camera photograph with limited UI detail; not a direct framebuffer export. |

All four files are historical images associated with the Stage 6 bare-metal engineering closeout. The two OOBE photographs show only the progress strip and do not represent a complete desktop screenshot. The exception image is retained as debugging history, not as a success capture.

## Evidence coverage by stage

| Stage | Image artifact in repository | Primary evidence currently used |
|---|---|---|
| 1 — Boot / RG-01 | None | QEMU + OVMF CI, serial logs, ELF64 negative tests. |
| 2 — Memory and scheduling | None | Unit tests, QEMU boot/self-tests, CI matrix. |
| 3 — IPC and capabilities | None | Unit tests and Ring 0 self-test serial evidence. |
| 4 — Storage and filesystem | None | QEMU ACPI/PCI/AHCI read-only self-tests and CI. |
| 5 — Networking and drivers | None | QEMU VirtIO-net, ARP/ICMP, DHCPv4, and TCP test output/CI. |
| 6 — Display, shell, and OOBE | Four monitor photographs listed above. | Host acceptance models and bare-metal boot/OOBE evidence; photographs are partial visual corroboration only. |
| 7 — ABI and native apps | None | ABI/lifecycle tests and four native-app QEMU runtime self-tests. |
| 8 — PE parser and test loader | None | Parser tests, QEMU serial markers, Ring 3 exit, and rollback fault-injection evidence. |

None means no corresponding image asset is committed in the inspected repository tree. It does not mean that no test evidence exists.

## Referenced but absent design mockups

The historical Workspace Overview v1.3 documents list PNG validation boards and matching SVG source files:

- AURORA_Keyboard_Focus_Validation.png
- AURORA_Touch_Interaction_Validation.png
- AURORA_Multi_Monitor_Workspace_Validation.png
- AURORA_Display_Scaling_Context_Anchor.png
- AURORA_Keyboard_Touch_MultiMonitor_Validation_Board.png
- Matching editable SVG files

These files are not present in the inspected repository tree. The associated specification describes them as static design mockups, not runtime captures. Do not link them as existing repository assets or use them as evidence until the actual files are committed and reviewed.

## Evidence handling rules

1. Do not fabricate, AI-generate, redraw, or retouch an image and label it as an actual runtime capture.
2. Label monitor photographs as photographs; do not describe them as direct framebuffer screenshots.
3. Pair each new capture with stage, commit, test scenario, capture date, and source-video or file SHA-256 where applicable.
4. Keep design mockups separate from runtime evidence and mark proposed/unvalidated interactions explicitly.
5. When an image is unavailable, link the real test, serial, or CI evidence instead of inserting a placeholder that could be mistaken for a capture.
