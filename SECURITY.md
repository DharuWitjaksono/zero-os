# Security Policy

ZERO OS is an experimental, hobby/research operating-system project. It has no stable release and is not production-ready. Security reports are welcome, but users must not rely on ZERO OS for security-critical or production workloads.

## Supported Versions

Only the latest commit on the `main` branch is currently considered supported for security reports.

There are no stable releases or maintained release branches.

## Reporting a Vulnerability

Please use GitHub Private Vulnerability Reporting:

1. Open the repository's **Security** tab.
2. Select **Report a vulnerability**.
3. Submit the report through the private reporting form.

Do not disclose vulnerability details, exploit instructions, or proof-of-concept (PoC) material in public issues, pull requests, or commits.

If **Report a vulnerability** is unavailable, Private Vulnerability Reporting may not be enabled for this repository. Do not create a public report containing sensitive details or a PoC. A public issue may be opened only to ask the maintainers to enable private reporting; keep that request non-sensitive and do not include technical reproduction details.

## Response Expectations

Reports are handled on a best-effort basis. There is no fixed response or remediation SLA, and ZERO OS does not operate a bug bounty program. A report does not guarantee acceptance, a fix, or a particular release timeline.

## Scope

### In scope

Security reports concerning these core components:

- `crates/zero-kernel`
- `crates/cap`
- `crates/vmm`
- `crates/zero-pe`
- `crates/virtio-net`

### Out of scope

The following are outside this policy's reporting scope:

- QEMU test harnesses and CI infrastructure.
- Documentation.
- The parked historical branch `docs/reconcile-audit-stage-0-6`.
- Issues caused solely by local environment incompatibilities or differences.

An out-of-scope classification does not imply that a report is invalid; it means the issue is not covered by this project's current security-reporting scope.

## Current Security Guardrails

The following are repository-level controls and recorded validation results, not a claim that ZERO OS is secure or production-ready:

- All 15 budget-0 crates enforce `#![forbid(unsafe_code)]`.
- `cargo-deny` checks advisories, licenses, and sources; `deny.toml` uses `ignore = []`.
- TRIAD-0 items D1, D2, and D3 are recorded as closed and verified within their documented scopes. D1 and D2 cover `zero-pe` relocation-target and import/IAT overlap validation; D3 covers the host-side parser/property and differential-test work. These results do not establish kernel integration or end-to-end Stage 8c-1 validation.

Passing a particular check establishes only the result and scope of that check on the commit where it ran. It is not a general security certification.
