# Documentation Index

This page is the navigation hub for maintained ZERO OS documentation. All maintained documents use professional US English. Historical documents are retained for traceability and must not be used as current status sources.

## Canonical project documents

| Document | Purpose | Authority |
|---|---|---|
| [README](../README.md) | Project introduction, current stage summary, verification entry points. | Public project overview. |
| [Master Blueprint v2.5](MASTER_BLUEPRINT_v2.5.md) | Architecture decisions, canonical stage roadmap, deferred gates, and system boundaries. | Canonical architecture and stage-status summary. |
| [TRIAD-0 Blueprint v1.0](TRIAD-0_BLUEPRINT_v1.0.md) | Three-layer engineering-assurance roadmap: unsafe/static-mut budgets, host-only differential testing, and isolated formal verification. | Complementary assurance plan; does not supersede architecture or subsystem specifications. |
| [DESIGN.md](../DESIGN.md) | AURORA v0.6 visual and interaction specification. | Current AURORA visual authority. |
| [Contributing Guide](../CONTRIBUTING.md) | Contributor workflow, review expectations, and evidence standards. | Contributor process. |
| [Repository Administration SOP](REPO_ADMINISTRATION.md) | GitHub governance, PR/CI attribution, snapshot lifecycle, and branch housekeeping. | Repository administration process. |
| [Standard PR Merge SOP v1.3](PR_MERGE_SOP_v1.3.md) | Evidence requirements, audit stop rules, PR sizing, risk handling, six merge gates, and post-merge controls. | **Mandatory PR review and merge policy for PR #40 onward.**
| [Global Deferred-Work Ledger](../todo/DEFERRED_WORK.md) | Single cross-stage register of open [DEFER] items and closure gates. | Normative location for non-fatal deferred work.
| [Verification Contract](VERIFICATION_CONTRACT.md) | Required evidence for implementation, tests, and runtime claims. | Verification policy. |
| [Repository Status Snapshot](REPO_STATUS_SNAPSHOT.md) | Dated observation of main, PRs, CI, branches, and repository settings. | Historical operational checkpoint only. |

## Technical specifications

| Document | Scope |
|---|---|
| [RG-01](research-gates/RG-01.md) | UEFI boot and QEMU/OVMF acceptance gate. |
| [Stage 7d Native Apps](stage-07d-native-apps-spec.md) | zero-monitor, zero-term, zero-settings, and zero-filer contracts. |
| [Stage 8a Console PE32+](stage-08-console-pe-spec.md) | Read-only PE32+ parser contract. |
| [Stage 8b PE Loader](stage-08b-pe-loader-spec.md) | Strict layout validation, mapping plan, test-only loader, rollback, and fixture provenance. |
| [Stage 8c-1 PE Loader](stage-08c-1-pe-loader-spec.md) | Compiler-produced PE32+ fixture, data-directory policy, DIR64 relocations, import resolution/IAT, and validation boundaries. |
| [ADR directory](adr/) | Architecture decision records. |
| [Visual evidence index](evidence/README.md) | Committed image inventory and evidence boundaries. |

## Stage trackers

The [todo index](../todo/README.md) links each stage tracker. Trackers contain work items and acceptance criteria; the Master Blueprint contains the consolidated status.

## Design references

The documents under design/aurora-v1.3/ are historical interaction proposals. They do not override DESIGN.md, which is the current AURORA v0.6 design authority. Their associated mockups must not be represented as repository assets unless the files are actually committed.

## Historical plans

- [Master Plan v1.1](MASTER_PLAN_v1.1.md) — archived early roadmap and reference matrix.
- [Master Blueprint v2.1](MASTER_BLUEPRINT_v2.1.md) — archived blueprint checkpoint superseded by the v2.4/v2.5 blueprint series.
- [Master Plan v2.1](MASTER_PLAN_v2.1.md) — archived early roadmap and reference matrix.
- [Master Blueprint v2.4](MASTER_BLUEPRINT_v2.4.md) — archived blueprint superseded by v2.5.

## Evidence and status rules

Use IMPLEMENTED, BUILT, TESTED, and VALIDATED as separate levels. A green CI run applies only to the exact commit and checks it executed. HOST-TESTED is not QEMU validation; QEMU validation is not bare-metal validation. See the Verification Contract and Repository Administration SOP before making release or merge claims.
