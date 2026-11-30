# Tasks — Autonomous App Builder

<img src="../../../assets/suite/tasks-flow.svg" alt="Task execution flow">

<img src="../../../assets/suite/tasks-screen.svg" alt="Tasks screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where Tasks appears in the General Bots desktop">

## What it is

Tasks is task management with AI autotask execution (registry description for `tasks`).

## Open it

The registry lists `tasks` as always visible and gives it a launcher default. Click **Start**, type **Tasks** and select its tile; see [Find an app](../../find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Start an intent | **Create New Intent**, **What would you like to accomplish?** |
| Run a request | **What would you like to do?**, **Create & Run** |
| Filter the list | **Task filters**, **All Tasks**, **Active Intents**, **Awaiting Decision**, **Paused**, **Blocked/Issues**, **Completed** |
| Choose execution | **Execution Mode**, **Automatic**, **Supervised**, **Manual Approval** |
| Resolve a decision | **Decision Required**, **Make Decision**, **Confirm Decision**, **Skip for Now** |
| Close a task | **✓ Complete**, **↩ Reopen**, **🗑 Delete** |
| Follow progress | **Task details**, **Task progress**, **Task output** |

1. Open **Tasks** and choose **Create New Intent**, or type a request and choose **Create & Run**.
2. Pick **Automatic**, **Supervised** or **Manual Approval** under **Execution Mode**.
3. When the list shows **Awaiting Decision**, open **Make Decision** and choose **Confirm Decision** or **Skip for Now**.

## Collaboration

- The task detail panel carries **💬 Comments** and **🔗 Share task**.
- The task owner shares first; until a colleague holds a grant, posting a comment is refused with `error-collab-owner-only`. After the grant both sides see the same thread with replies, reactions and resolve.

## Limits

- **Select a task** / **Select a task to view details** and **No actions yet** / **Missing information** are the app's own empty states.
- **Service unavailable** is the message when the backing service cannot be reached.
- The shipped filters are the seven named above; no eighth filter is declared in the markup.

## Related

- [Workflow](../../../dev/multi-agent/workflow.md)
- [App generation](../../../dev/multi-agent/app-generation.md)
- [Data model](../../../dev/multi-agent/data-model.md)
- [Designer](./designer.md)
- [HTMX architecture](../htmx-architecture.md)
