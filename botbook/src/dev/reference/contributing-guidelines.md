# Instructions for Logging Issues 🟡 BETA

Issues are the tracking mechanism: search first, measure the problem, then close only with evidence.

<img src="../../assets/guides/dev-map.svg" alt="Where this topic sits in the Developer guide">

## Issue lifecycle

| Stage | Evidence required |
|---|---|
| Open | Scope, measured numbers and reproduction steps |
| Work | Disjoint owned files, no commit by the agent |
| Review | Diff, guards and targeted test output |
| Close | Per-criterion evidence attached by the driver |

## 1. Search for Duplicates

Search existing issues before opening a new one. Long reviews stay reviewable when one issue carries the scope and the numbers measured for that scope (botbook `AGENTS.md`, Workflow).

## 2. Do you have a question?

A question is not a bug report. Ask in the appropriate channel; if the answer becomes a documented behaviour, it belongs in BotBook, not in an issue.

## 3. Did you find a bug?

Include:
- the product version from the root `Cargo.toml`;
- the exact command or UI route used;
- observed result and expected result;
- command output, file:line or screenshot evidence;
- no tokens, passwords or internal addresses.

## 4. Do you have a suggestion?

A suggestion becomes an issue with the problem statement and the acceptance criteria. Plans and status tables live in issues, not in documentation.

## Instructions for Contributing Code

Code changes are made in the working tree by agents with disjoint owned files; no agent commits or pushes. The driver verifies evidence, runs the tests and commits per area.

## Contributing bug fixes

Root-cause the defect offline, fix only the owned files and report the changed paths with a short diff. A fix is closed only when a test or browser check shows the corrected behaviour.

## Contributing features

Expose a new capability through one of the two unified surfaces: UI plans for the web channel, BASIC keywords, tools or app commands for chat. Register it in the command catalog and seed demo data where needed (root `AGENTS.md`, Adding New Features Workflow).

## Legal

The project is MIT licensed and the copyright holder is General Bots. Third-party notices are kept in `LICENSES-desktop.md`.

## Housekeeping

Use English messages, keep files under 450 lines and do not add lint exceptions. Update BotBook when user-facing behaviour changes.

## You need to be able to run your system

Reproduce locally with a debug build and the canonical ports. Do not run a paid model locally; boteval runs on CI only.

## Limits

- No agent commits, pushes or closes an issue; only the driver does.
- Secrets and internal addresses never appear in an issue or in documentation.
- A plan is never written as a Markdown file — it lives in issues.
- Closing requires per-criterion evidence, not an assumption.

## Related

- [Community Guidelines](./community.md)
- [Pull Requests](./pull-requests.md)
- [Development Setup](./setup.md)
- [Chapter 12: Ecosystem & Reference](./README.md)
