# App Generation 🟡 BETA

App generation compiles an intent into a task manifest, persists sources under the bot's Drive tree and exposes the result through the Designer and task APIs.

![App Generation Flow](../../assets/05-multi-agent/app-generation-flow.svg)

![Developer guide map](../../assets/guides/dev-map.svg)

## How It Works

| Stage | Code |
|---|---|
| Intent classified | `botautotask::intent_classifier` |
| Plan compiled | `botautotask::intent_compiler` and `task_manifest` |
| Tables attached | `source_edit::attach_tables` |
| Sources persisted | `source_persist` |
| Logs recorded | `app_logs` / `/api/app-logs*` |

## What Gets Created

A generated app consists of sources under `.gbdrive/apps/{appname}/`, optional tables and compiled artifacts. Sources are written through the task handlers; `.ast` files are build artifacts.

## Modifying Your App

Use the Designer routes to load, save, validate and export files, or `POST /api/designer/modify` for an LLM-driven modification. See [Designer](./designer.md).

## Multiple Apps, Shared Data

Apps in one bot share the bot's table scope. A table is attached to a task manifest through the sources routes, not by copying data between apps.

## Generation Process

1. Describe the app in the Designer or Automations surface.
2. Classify and compile the intent.
3. Review the plan and any approval request.
4. Execute and inspect the generated sources and app logs.

## Limits

- No app is created until a plan is executed and sources are persisted.
- Generated sources are not the source of truth for git-owned `.gbdialog` scripts.
- No UI is generated outside the apps the product profile exposes.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## Next Steps

- [Designer Guide](./designer.md) - All modification commands
- [Data Model](./data-model.md) - Understanding table definitions
- [Task Workflow](./workflow.md) - Execution lifecycle
