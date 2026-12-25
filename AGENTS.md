# Shared Repository Rules (Gemini + GitHub Copilot)

- **Offload-First:** Builds, tests, clippy, `cargo-deny`, and QEMU+OVMF verification run in GitHub Actions (`ubuntu-24.04`). Do not run blind heavy builds locally unless explicitly requested.
- **Local shell (Windows):** PowerShell 5.1 only (NO `&&`, NO ternary `? :`, NO empty `catch {}`, use `$ErrorActionPreference = 'Stop'`, `-UseBasicParsing`, `-LiteralPath`, and UTF-8 without BOM).
- **Fail-closed:** Never use `or-true` masking in CI, lint-suppression attributes to hide bugs, or blind `git add .`. Always run `git status --short` and `git diff --stat` before committing, and pass `scripts/anti-cheat-check.sh staged` (no `--no-verify`).
- **Rust `no_std` / kernel safety:** Keep every `unsafe` block minimal with a clear `// SAFETY:` invariant comment. Never create aliased `&T`/`&mut T` references over MMIO/DMA memory.
- **Clean-room & visual firewall:** Never copy GPL/LGPL or proprietary Windows code/assets (including GPLv3 `fursonek/smooth` binary — only MIT/Apache-2.0 crates `motion`/`shapes`/`compose` may be referenced). Keep architecture synced with `docs/MASTER_PLAN_v2.1.md` and visual rules aligned to `DESIGN.md` (AURORA v0.6 `50% Apple x 50% HarmonyOS`, Windows 11 `OUT OF PILLAR`, CreativeFlow AI forbidden, no Win32/GDI+ code from WinRust).
- **Scope discipline:** Change only the files required by the task/issue. Add at least 1 regression or negative test for logic/boundary fixes.
- **Honest verification:** Never claim a fix or gate is `VALIDATED` without real test/CI/boot output; mark unverified items `UNKNOWN`.
