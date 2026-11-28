# Conversation Workspace

**What it is.** The chat-first desktop surface where a conversation, its activity blocks, file attachments and consent decisions share one turn. It is the `assistant` shell, not the older multi-window suite shell.

**Open it.** Open the desktop app, or `suite/desktop.html` in a browser with the local API running. The shell opens the WebSocket only after `/api/auth` answers.

**Do this.** Send one message, read the reply, resolve any permission card, then decide the next message. Do not batch messages while a card is open.

**Limits.** A new message while a card waits replaces the turn. A consent decision belongs to the owner of the conversation only.

## Architecture

| Layer | Source |
|---|---|
| Shell modules | `botui/ui/suite/assistant/modules/NN_*.js`, ordered, `"use strict"` IIFEs on `window.GBAssistant` |
| Identity gate | `A._authReady` in `99_init.js` gates `A.connectWs` |
| Turn pipeline | `pipeline/` in botserver, including `llm/`, `vm_consent/`, `turn_progress.rs` |
| Persistence | `user_sessions` and `message_history`, with encrypted message text |

A socket opened before authentication carries empty ids, so the shell waits for the auth answer.

## Enabling

The gbgov edition uses the assistant shell through `.product.gblite` (`shell=assistant`, `apps=chat,drive`). Agent mode needs a working Incus/WSL2 wrapper; without it the mode is disabled gracefully at runtime.

## Event vocabulary

Activity blocks arrive as `gb.activity` events with `{id, kind, status}`, where status is `started`, `completed`, `failed` or `needs_input`. The same id updates the block in place.

## Tools

| Tool family | Behaviour |
|---|---|
| BASIC keywords | Registered in the keyword crates |
| Tool scripts | Compiled `.ast` run through Rhai |
| Subscription agents | `sub:<provider>[/<model>]`; selecting one implies the Agent switch for the turn |
| Live artifacts | Files produced in the VM during the turn |

## Rendering

### Tool results become an answer

The model turns structured tool output into user-facing text. Text meant only for the model goes through `native_tools::tell_model` / `ModelOnly`, never into the visible answer.

### Agent VM lifetime

Each subscription turn re-checks the VM before refusing. Incus calls have deadlines, and a stuck call is killed with its process tree. WSL stops the distro about 15 seconds after the last client, which wipes tmpfs — nothing a bridge needs may live there.

### Live terminal runs

The Codex bridge uses `codex app-server` with an untrusted approval policy and pinned CLI packages. The Claude Code bridge uses stream-json with a permission-prompt tool so every tool asks. Both self-check that the CLI really prompts; otherwise the turn refuses with `agent_unsafe_version`.

### Takeover

The "Rode/Run …" text shortcut is skipped in the assistant shell: those messages go to the model rather than being executed as a native action.

### Attachments from Drive and live artifacts

Attachments come from Drive or from files produced inside the VM. The file icon is coloured by extension through the UI's own mapping; do not add ad-hoc colours.

### Consent cards

One gate issues tickets for VM actions: `pipeline/vm_consent/ask(identity, VmAction)` returns a decision and `report` records it. Grants are stored as `vm:<agent>:<thread>` with conversation scope. "Allow all" is VM-only and never covers agent credentials. The card is rendered by `08_consent.js` / `08b_consent_vm.js`, with the bar in `08c_consent_vm_bar.js` and the send confirmation in `08d_consent_vm_wait.js`; block steps live in `12d_block_vm.js`.

### Inline file previews

File previews render inside the answer. A preview is a view of an artifact, not a new permission to run code.

## Storage

Message text is encrypted at rest (`content_encrypted`). For reconstructing a turn, use `role`, `llm_model`, `llm_engine`, `llm_provider` and `created_at` rather than the encrypted body. Refused turns log a structured refusal line; a stalled turn logs its stage.

## Resume and steering

A conversation can resume from its session. A new message while a permission card is open replaces the turn, so answer the card first.

## Tests and gates

The rig uses `GB_RIG_FAKE_VM=1` to fake VM execution behind the ticket check. Browser tests use Chrome DevTools Protocol, one tab per active case. Never run paid evaluation locally.

## Quality dashboard

Use the monitoring app for live health and the log for stage lines. A refused turn reports a code such as `agent_not_linked`, `account_model_off` or `free_model_unavailable`, with parameters on the error frame.

## Tool discovery and manifests

Capabilities are described in compact manifests, not in one large prompt. The UI plan manifest reads the app registry; chat capabilities come from registered keywords, tool scripts and `.mcp.json` files in the bot's `.gbdialog/`.

## Privacy: locked conversations (#1682)

A locked conversation is scoped to its owner. Only that owner may resolve a consent card; the enforcement lives in `botconsent/src/enforce/resolve.rs`.

## Portable skills (#1681)

Skills remain authored content with a language contract. They are not embedded in the shell's translation catalogue.

## Generated apps for external hosts (#1676)

An app generated for an external host runs outside this workspace. Do not treat its UI as a source for desktop labels.

## Desktop settings and takeover (#1675, #1677)

Settings carries engine choice, language, theme and account state. A selected subscription model locks the Agent switch on until another model is chosen.

## Visual language (chat surface)

All colours, radii, shadows and motion come from `--id-*` tokens. Focus is a box shadow, not an outline colour. Block states use chips: **Executando**, **Concluído**, **Falhou**, **Precisa de você**.

## Related

- [First-Run Wizard (Desktop Edition)](./first-run-wizard.md)
- [Agentic UI Orchestration](./agentic-ui-orchestration.md)
- [Chapter overview](./README.md)
