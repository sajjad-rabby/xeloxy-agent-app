# The XELOXY documents

Every document in this repository, and what it is for. The ones at the root
of the repository are the ones a reader meets first; the ones here are the
working record behind them.

| | |
| --- | --- |
| [`../README.md`](../README.md) | What the product is, and the two things that make it different. |
| [`../ARCHITECTURE.md`](../ARCHITECTURE.md) | How the Rust application is put together, and where the boundaries sit. |
| [`../CONTRIBUTING.md`](../CONTRIBUTING.md) | The four gates, the interface map, and how to release. |
| [`../CODE_OF_CONDUCT.md`](../CODE_OF_CONDUCT.md) | The rules of the contributor team, and what happens when they are broken. |
| [`../SECURITY.md`](../SECURITY.md) | The threat model, the current posture, and how to report a problem. |
| [`../INSTALLATION.md`](../INSTALLATION.md) | Installing, upgrading and removing XELOXY. |
| [`../THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md) | The licences of XELOXY and of the assets it ships. |

---

## Where the work stands

| Document | What it answers |
| --- | --- |
| [BUILD_STATUS.md](BUILD_STATUS.md) | What is built, what is verified, and what is not. The live status. |
| [RELEASE_STATUS.md](RELEASE_STATUS.md) | The release identity, the artifact hashes, and what has and has not been published. |
| [MASTER_TODO.md](MASTER_TODO.md) | The plan for the frontend rebuild and the commercial Windows release. |
| [QUEUE_STATUS.md](QUEUE_STATUS.md) | The work queue and where each item stands. |
| [PLAN_RECHECK.md](PLAN_RECHECK.md) | The plan checked against what is actually in the repository. |
| [CONTINUATION_AUDIT.md](CONTINUATION_AUDIT.md) | What is really there, checked against a file, a route or a live response. |
| [FINAL_CONSOLIDATED_REPORT.md](FINAL_CONSOLIDATED_REPORT.md) | The closure report for the 0.1.0 Gumroad release. |

## Architecture and engineering

| Document | What it answers |
| --- | --- |
| [FRONTEND_BOUNDARY.md](FRONTEND_BOUNDARY.md) | What the interface is allowed to know, and where the line is. |
| [UI_CONTRIBUTING.md](UI_CONTRIBUTING.md) | How to work on the interface, and what a UI change has to prove. |
| [BACKEND_GAP_MAP.md](BACKEND_GAP_MAP.md) | Every route the server exposes, what uses it, and how it fails. |
| [SIDECAR_ISOLATION.md](SIDECAR_ISOLATION.md) | The sidecar hang: what it was, and what fixed it. |
| [QUEUE_STEER_IMPLEMENTATION_PLAN.md](QUEUE_STEER_IMPLEMENTATION_PLAN.md) | The typed `send` / `queue` / `steer` contract. |
| [DESIGN_SYSTEM.md](DESIGN_SYSTEM.md) | The glass design language: colour, type, spacing, surfaces. |
| [UI_SPEC.md](UI_SPEC.md) | What each screen is for, and what it must show. |
| [UI_DECISIONS.md](UI_DECISIONS.md) | Every interface decision, with the reason and the evidence. |
| [DESIGN_AUDIT.md](DESIGN_AUDIT.md) | The interface audit. |
| [DESIGN_QA_REPORT.md](DESIGN_QA_REPORT.md) | The design QA pass, with the before-and-after captures. |
| [DATA_HONESTY.md](DATA_HONESTY.md) | What the interface claims, and whether the claim is true. |
| [PROVIDER_MARKS.md](PROVIDER_MARKS.md) | The provider marks: local, deterministic, never fetched. |

## The installer and the release

| Document | What it answers |
| --- | --- |
| [INSTALLER_ARCHITECTURE.md](INSTALLER_ARCHITECTURE.md) | How the setup is put together. |
| [INSTALLER_DEPENDENCY_MANIFEST.md](INSTALLER_DEPENDENCY_MANIFEST.md) | What the setup needs, what it detects, and what it ships. |
| [INSTALLER_SECURITY_AND_INTEGRITY.md](INSTALLER_SECURITY_AND_INTEGRITY.md) | How the setup protects the machine, and what it cannot protect against. |
| [INSTALLER_INSTALL_UPGRADE_UNINSTALL_TESTS.md](INSTALLER_INSTALL_UPGRADE_UNINSTALL_TESTS.md) | The install, upgrade and uninstall checks and their results. |
| [INSTALLED_BUILD_EVIDENCE.md](INSTALLED_BUILD_EVIDENCE.md) | What the installed build actually did on this machine. |
| [FINAL_INSTALLER_TEST_REPORT.md](FINAL_INSTALLER_TEST_REPORT.md) | The evidence for the published NSIS setup. |
| [FINAL_RELEASE_REPORT.md](FINAL_RELEASE_REPORT.md) | The closure record for the 0.1.0 release. |
| [WINDOWS_CODE_SIGNING_OPTIONS.md](WINDOWS_CODE_SIGNING_OPTIONS.md) | The signing options, and what each one costs. |
| [COMMERCIAL_DISTRIBUTION.md](COMMERCIAL_DISTRIBUTION.md) | How XELOXY is sold and delivered, and the disclosures that travel with it. |
| [GUMROAD_LICENSE_INTEGRATION.md](GUMROAD_LICENSE_INTEGRATION.md) | How Gumroad fits into distribution, and what was deliberately left out. |
| [GUMROAD_RELEASE_NOTES.md](GUMROAD_RELEASE_NOTES.md) | The release notes that went out with 0.1.0. |
| [LICENSE_NOTE.md](LICENSE_NOTE.md) | The licence of the product and of the assets. |
| [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) | The full Rust dependency licence list, generated from `cargo metadata`. |

## Security

| Document | What it answers |
| --- | --- |
| [../SECURITY.md](../SECURITY.md) | The threat model, the posture, and how to report privately. |
| [FINAL_SECURITY_AUDIT.md](FINAL_SECURITY_AUDIT.md) | The security review of the whole Rust workspace. |
| [history/SECURITY_AUDIT-2026-11-20.md](history/SECURITY_AUDIT-2026-11-20.md) | The earlier audit, with its four findings and their remediations. |

## Features

| Document | What it answers |
| --- | --- |
| [AVATAR_MODULE.md](AVATAR_MODULE.md) | The avatar's protected, isolated contract. |
| [AVATAR_ASSET_RIGHTS.md](AVATAR_ASSET_RIGHTS.md) | Where the avatar likeness comes from and what it allows. |
| [SKILLS.md](SKILLS.md) | The skill inventory and how skills are reviewed. |
| [SKILL_MIGRATION_REPORT.md](SKILL_MIGRATION_REPORT.md) | What the personal skills migration moved, and what it refused. |
| [slack-connector.md](slack-connector.md) | The Slack connector, its scopes and its approval gates. |
| [disassembler-mvp-part1-spec.md](disassembler-mvp-part1-spec.md) | The local disassembler: the specification, part 1 of 4. |
| [disassembler-mvp-part2-spec.md](disassembler-mvp-part2-spec.md) | The local disassembler: the specification, part 2 of 4. |
| [disassembler-mvp-part3-spec.md](disassembler-mvp-part3-spec.md) | The local disassembler: the specification, part 3 of 4. |
| [disassembler-mvp-part4-spec.md](disassembler-mvp-part4-spec.md) | The local disassembler: the specification, part 4 of 4. |
| [disassembler-mvp-part5-plan.md](disassembler-mvp-part5-plan.md) | The local disassembler: the test strategy and the release gate. |
| [DESKTOP_TAKEOVER_PARITY.md](DESKTOP_TAKEOVER_PARITY.md) | Desktop takeover and crew parity against OpenWork 0.18.72. |
| [OPENWORK_0_18_72_PARITY.md](OPENWORK_0_18_72_PARITY.md) | The source-backed comparison with OpenWork 0.18.72. |
| [WP_C_MAPPING.md](WP_C_MAPPING.md) | The OpenWork backend model, mapped onto the Rust dual engine. |

## The machine

| Document | What it answers |
| --- | --- |
| [DEVELOPMENT_LAYOUT.md](DEVELOPMENT_LAYOUT.md) | The three trees, and what belongs in each. |
| [C_CLEANUP.md](C_CLEANUP.md) | Exactly what XELOXY leaves on the C: drive. |
| [BACKUP_RECOVERY.md](BACKUP_RECOVERY.md) | What was backed up, where it went, and how to restore it. |
| [PRIVATE_GITHUB_WORKFLOW.md](PRIVATE_GITHUB_WORKFLOW.md) | How the private repository is set up and what keeps it private. |

## Reference material

| Document | What it answers |
| --- | --- |
| [REFERENCE_ANALYSIS.md](REFERENCE_ANALYSIS.md) | The written analysis of Hermes and OpenWork. |
| [screenshots/README.md](screenshots/README.md) | The current captures, what each shows, and how to verify one without looking at it. |
| [ui-mockup/README.md](ui-mockup/README.md) | The mockups the interface was measured against. |
| [WP_B_PARITY.md](WP_B_PARITY.md) | The OpenWork-shaped shell parity report. |
| [WP_B_CHECKPOINT.md](WP_B_CHECKPOINT.md) | The WP-B checkpoint: what was proven, and what was not. |
| [WP_C_CHECKPOINT.md](WP_C_CHECKPOINT.md) | The WP-C checkpoint. |

## History

These are dated records. They are kept because they say what was believed at
the time and what was checked then. They are **not** the current status — the
documents at the top of this page are. Where a record names a screenshot or a
path that has since moved, it says so in a note at the top.

| Document | Date |
| --- | --- |
| [history/BUILD_STATUS-2026-11-16.md](history/BUILD_STATUS-2026-11-16.md) | 2026-11-16 |
| [history/CONTINUATION_AUDIT-2026-11-07.md](history/CONTINUATION_AUDIT-2026-11-07.md) | 2026-11-07 |
| [history/MASTER_TODO-pre-rebuild-2026-11-19.md](history/MASTER_TODO-pre-rebuild-2026-11-19.md) | 2026-11-19 |
| [history/QUEUE_STATUS-pre-rebuild-2026-11-19.md](history/QUEUE_STATUS-pre-rebuild-2026-11-19.md) | 2026-11-19 |
| [history/SECURITY_AUDIT-2026-11-20.md](history/SECURITY_AUDIT-2026-11-20.md) | 2026-11-20 |
| [history/UI_SPEC-pre-rebuild-2026-11-19.md](history/UI_SPEC-pre-rebuild-2026-11-19.md) | 2026-11-19 |

---

## Keeping this index honest

A document that no longer says something true is worse than no document. When
a change makes a document wrong, fix the document in the same commit, and
when a document is superseded, move it to `history/` with its date rather than
leaving it to be found and believed.

The rule the repository follows is simple: **a record states what was checked,
and says when.** A claim with no date and no evidence is a rumour.

### A note on the old branch name

Several documents name the branch `wip/phase0-2026-11-07`. That branch was
consolidated into `main` on 2026-12-14 and deleted from the remote. Those
documents are **dated records** — a build record, an audit, a parity check —
and the branch name in them says where the work stood on the day it was
checked. It is left as it was, because changing it would make the record
false. The live status is on [`BUILD_STATUS.md`](BUILD_STATUS.md),
[`RELEASE_STATUS.md`](RELEASE_STATUS.md) and
[`PRIVATE_GITHUB_WORKFLOW.md`](PRIVATE_GITHUB_WORKFLOW.md).
