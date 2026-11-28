# Agentic UI Orchestration & Universal Search

**What it is.** Two mechanisms that let the LLM act on the web surface: a validated `__ui_plan__` block that drives apps, and a universal search endpoint that finds entities across sources.

**Open it.** Read `botserver/src/main_module/ui_plan/` on the server and `botui/ui/suite/js/gb-search.js` plus `botui/ui/suite/js/ui-orchestrator/` in the shell.

**Do this.** Ask for a UI action in Chat, inspect the returned plan, and confirm the steps before treating the result as done.

**Limits.** The client never trusts LLM output directly; the backend validates every step. Search is a web-channel surface, not a chat keyword.

## 1. Message Types

`botlib/src/message_types.rs` defines the integers. `UI_ACTION` is `9`; tool execution is `6` and bypasses the model. A plan arrives as a UI action frame, not as a tool frame.

## 2. UI Plan Protocol

The model emits a JSON block keyed by `__ui_plan__`. `UI_PLAN_TRIGGER` in `ui_plan/mod.rs` locates it; `sanitize_value.rs` parses and bounds it.

| Bound | Value |
|---|---|
| Steps per plan | `MAX_UI_STEPS` = 200 |
| String value length | `MAX_VALUE_LEN` = 500 |

### Step operations

`UiOp` registers `open`, `click`, `fill`, `select`, `submit`, `wait`, `cell`, `menu` and `download`. Steps may carry an app, an optional window id, a label, a field, a value, a delay, a cell address, colours and a menu path. The window id keeps chat↔document side-by-side sessions from steering each other.

### Backend validation (`server/src/main_module/ui_plan.rs`)

The path in the heading is historical. The code today lives in the directory `botserver/src/main_module/ui_plan/`, with `mod.rs`, `sanitize_value.rs` and `ui_automation_instructions.rs`. The validator rejects plans that exceed the step or value bounds and refuses operations the client has not advertised.

## 3. LLM Instruction Injection

`ui_automation_instructions()` builds a compact manifest from the app registry: each app's id, title, description and the apps it can drive. The manifest tells the model which verbs exist without embedding a full prompt, and filters capabilities by role.

## 4. Streaming Interception (`llm.rs`)

Model output is inspected for the plan trigger before it is rendered as a normal answer. A plan is handed to the orchestrator; ordinary text is streamed to the chat surface as usual.

## 5. Universal Search

### Backend endpoint

The search family is under `/api/search`, including `/api/search/entities`, `/api/search/entity`, `/api/search/stats`, `/api/search/settings` and reindex routes. The generated REST reference is the authority for method and payload.

### Frontend (`js/gb-search.js`)

`gb-search.js` drives the shell's search box and renders entity results. The taskbar search label in the catalog is **Search...**.

## 6. Frontend Orchestrator (`js/ui-orchestrator.js`)

The heading names the older single-file module. The current surface is `botui/ui/suite/js/ui-orchestrator/`, containing numbered modules such as `01_overlay.js`, `02_steps_a.js`, `02_steps_b.js`, `02b_steps_menu.js` and `99_execute.js`, loaded in order.

## 7. Files Changed

| Layer | Source |
|---|---|
| Plan types and bounds | `botserver/src/main_module/ui_plan/mod.rs` |
| Parsing and validation | `botserver/src/main_module/ui_plan/sanitize_value.rs` |
| Capability manifest | `botserver/src/main_module/ui_plan/ui_automation_instructions.rs` |
| Shell search | `botui/ui/suite/js/gb-search.js` |
| Shell executor | `botui/ui/suite/js/ui-orchestrator/` |

## 8. Security

1. Validate every plan server-side; never execute raw model output.
2. Filter admin-only capabilities by role before building the manifest.
3. Bind steps to a window id in multi-window sessions.
4. Enforce the same role rule in the executor, not only in the prompt.

## Related

- [App Action Model](./app-action-model.md)
- [WebSocket Protocol](./ws-protocol.md)
- [Chapter overview](./README.md)
