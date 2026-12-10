# Execution Model 🟡 BETA

Every General Bots BASIC script runs the same way: the compiler turns the
`.bas` source into an AST and the Rhai engine evaluates it on a blocking script
thread. There is no second compiler and no pragma that selects a different
engine.

## What actually happens

1. The Drive monitor notices the script and the compiler produces the AST.
2. A script turn runs on a blocking thread; registered keywords bridge to async
   Rust work through channels.
3. `HEAR` suspends that thread until the user replies or the bot's
   `hear-timeout-secs` setting expires. Code above `HEAR` is not re-run when the
   answer arrives.

A line beginning with `#` is treated as a comment by the syntax transforms
(`botbasic_compiler/src/syntax_transforms/`). There is no `#workflow` pragma,
no step compiler, and no `botserver/WORKFLOW_PLAN.md` in this repository.

## Durable progress is separate from execution

`botbasic_ai/src/keywords/orchestration.rs` registers keywords that journal a
multi-step run in the `workflow_executions` table:

| Keyword | Effect |
|---|---|
| `ORCHESTRATE WORKFLOW "<name>"` | inserts a run with `status = running`, `current_step = 1`, and a `state_json` blob |
| `STEP <n>: BOT "<bot>" "<action>"` | records that step `n` was reached and stores `last_bot` / `last_action` |
| `STEP <n>: BOT "<bot>" "<action>" PARALLEL` | the same, and appends to `parallel_branches` |
| `STEP <n>: BOT "<bot>" "<action>" ON ERROR "retry\|skip\|abort"` | stores the failure strategy; other values are rejected |

Two limits matter when reading that feature:

- A `STEP` records progress; it does not dispatch the named bot or run the named
  action, so the row is a journal, not a job queue.
- The startup pass `resume_workflows_on_startup` logs
  `Resuming workflow … at step N` and then calls `execute_resumed_workflow`,
  which only logs. A restart preserves the record, not the work.

A second module, `botbasic_ai/src/keywords/workflow_dag.rs`, declares DAG
markers (`IF … THEN "<label>"`, `PARALLEL … WITH … AND …`, `MERGE "<name>"`,
`ON ERROR CALL "<handler>"`) by writing nodes into the same `state_json`. The
executor for that graph is not in this repository.

## Where the owner page is

The maintenance copy of this material lives in the Dev edition:
[Basic runtime](/dev/en/04-assistant-ai/basic-runtime.html).
