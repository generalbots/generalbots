# Chapter 02 – Package Documentation Overview 🟡 BETA

A General Bots application is a `.gbai` directory whose sibling prefixes hold configuration, dialog scripts, knowledge and files.

## Package map

| Prefix | Holds | Page |
|---|---|---|
| `.gbai` | The application root and its sibling package directories | [gbai.md](gbai.md) |
| `.gbdialog` | BASIC `.bas` scripts, including `start.bas` and `tables.bas` | [gbdialog.md](gbdialog.md) |
| `.gbdrive` | User files and media | [gbdrive.md](gbdrive.md) |
| `.gbkb` | Knowledge-base documents | [gbkb.md](gbkb.md) |
| `.gbot` | Channel prompts and bot configuration | [gbot.md](gbot.md) |
| `.gbtheme` | UI theming assets | [gbtheme.md](gbtheme.md) |

## Runtime source

The runtime materializes these prefixes through Drive (OtterIO buckets). For git-owned bots the `.gbdialog/` scripts and `.gbot/` prompts come from the bot's ALM repository — the repository is the source of truth, and the Drive copy is a materialized artifact. `.gbkb/` and `.gbdrive/` remain Drive-owned. This split is specified in the root `AGENTS.md`.

| Prefix | Source of truth |
|---|---|
| `.gbdialog`, `.gbot` | Bot ALM repository (git-owned bots) |
| `.gbkb`, `.gbdrive` | Drive (OtterIO) |
| `.gbtheme` | Repository assets |

## Limits

| Claim | Status |
|---|---|
| A per-bot `.gbai` bucket | Not the layout described in the root `AGENTS.md`; an org workspace can hold several bots under one `.gbai` prefix. |
| Exact file counts or quotas per prefix | Not asserted here; read the runtime authority before quoting a number. |

## Related

- [Architecture Overview](./architecture.md) — where the packages sit in the runtime.
- [Bot Templates](./templates.md) — shipped `.gbai` starting points.
