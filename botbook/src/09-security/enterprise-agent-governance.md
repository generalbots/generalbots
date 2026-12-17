# Enterprise Agent Governance 🟡 BETA

> **Centralized monitoring, token auditing, and safety guards for AI agents**

## Overview

Enterprise Agent Governance provides administrators with a centralized control room to observe, audit, and secure all AI agents operating across the workspace. It combines real-time telemetry, dynamic security guards, script execution isolation, and a live dashboard with kill-switch capabilities.

## Architecture

```
┌─────────────────────────────────────────────────┐
│              Governance Dashboard (HTMX)         │
│  ┌──────────┐ ┌──────────┐ ┌──────────────────┐ │
│  │ Live     │ │ Token    │ │ Kill Switches    │ │
│  │ Metrics  │ │ Auditing │ │ (bot-level)      │ │
│  └──────────┘ └──────────┘ └──────────────────┘ │
└──────────────────────┬──────────────────────────┘
                       │ SSE / WebSocket
┌──────────────────────▼──────────────────────────┐
│              Metrics Ingestion Pipeline          │
│  ┌──────────┐ ┌──────────┐ ┌──────────────────┐ │
│  │ LLM Call │ │ Tool     │ │ Script           │ │
│  │ Intercept│ │ Execution│ │ Guard            │ │
│  └──────────┘ └──────────┘ └──────────────────┘ │
└──────────────────────────────────────────────────┘
```

## Telemetry Ingestion

A middleware intercepts all LLM calls and tool executions across the system, ingesting:

| Metric | Description |
|--------|-------------|
| Timestamp | Event time |
| Bot ID | Which bot triggered the event |
| Session ID | User session context |
| Model | LLM model used |
| Prompt tokens | Input token count |
| Completion tokens | Output token count |
| Tool name | Executed tool/script |
| Latency | Execution duration |

Metrics are persisted to the database and pushed to Valkey for live dashboard rendering via SSE.

## Dynamic Security Guards

The script guard (`script_guard.rs`) inspects Rhai BASIC scripts before execution, detecting 17+ dangerous patterns:

| Pattern | Detection |
|---------|-----------|
| Secret key leakage | Reads from `/tmp/vault-token-gb`, env vars |
| Shell injection | `Command::new()`, shell execution |
| File system escape | Writes outside `.gbdrive/` |
| Network probing | Internal IP/port scanning |
| Resource exhaustion | Infinite loops, excessive allocations |

Blocked events are logged to an immutable `security_audit_logs` table.

## Capability Policy Contract (#3574)

A suggestion, a retrieval hit, an imported file and model output are **requests**.
None of them is a grant. Authority is either the session association the bot
script created (`USE TOOL`) or a stored permission; content can describe an
action but never authorise one.

Paths below are repository-relative. `botconsent/…` abbreviates
`botserver/crates/botconsent/src/…`; every other backend path is under
`botserver/src/core/bot/`.

### Capability classes

| Class | What it covers | Decision | Enforced at |
|---|---|---|---|
| **Read-only** | `find`, `list`, `search`, `get`, `status`, `read`, `stats`, `open`, `dashboard`, `diagnosis` | Classified `read`, lowest risk. There is no unconditional read bypass: the first use on an application still needs a grant. | `pipeline/api_call/consent_class.rs:6-31`, `botconsent/models.rs:74-83`, `botconsent/enforce/authorize.rs:38-102` |
| **Requires explicit approval** | `delete` and `payment` on every call; every other class until a grant exists | Pending request card. `delete` and `payment` ignore a stored "always" grant (`DESTRUCTIVE_CLASSES`); the answer can be once, run, workspace, conversation or always. | `botconsent/models.rs:50-57`, `botconsent/enforce/authorize.rs:52-56`, `botconsent/enforce/resolve.rs:31-36` |
| **Unavailable by policy** | A tool the session was never given; an unknown consent class; a build without the consent feature | Refused before any script or app command runs; the refusal is logged or audited. Without the feature the gate is open (legacy behaviour). | `tool_authority.rs:39-49`, `tool_context.rs:14-30`, `pipeline/tool_exec/direct.rs:49-74`, `pipeline/tool_exec/script.rs:31-44`, `ws/stream/tool_call.rs:94-107`, `botconsent/enforce/authorize.rs:44-45`, `consent_gate.rs:65-73` |

One gap in this class: the gate's `NoScript` denial
(`tool_authority.rs:46-48`) is unit-tested only. Every live caller passes
`script_present = true`, and an unresolved script is logged and skipped in
`pipeline/tool_exec/direct.rs:40-44` without a user-visible refusal.

### Lifecycle

The contract has five states. Production implements two partial state machines;
the exact five-state model with these names exists only in the Rust test fixture
port the botui tests use
(`scripts/botcheck/src/bin/ui_tests_batch_11/recording_tool_adapter.rs:7-13`,
transitions at `230-421`). It is a test contract, not a server guarantee.

| State | Meaning | Production equivalent | Enforced at |
|---|---|---|---|
| **Proposed** | An action and a target are described; nothing is authorised. | Consent `PendingRequest`; approval `Draft` → `InReview` | `botconsent/enforce/service.rs:26-37`, `botconsent/enforce/authorize.rs:79-102`, `botconsent/approvals/types.rs:37-47`, `botconsent/approvals/engine.rs:55-81` |
| **Approved** | One action, one target or version and one actor are bound. | Parked allow-once entry; stored grant row; approval `Approved` or `Signed` | `botconsent/enforce/resolve.rs:31-36`, `120-145`, `botconsent/approvals/engine.rs:123-136` |
| **Completed** | The approved effect was applied once. | `Published` artefact for approvals. Consent records `granted`, not completion. **Gap for consent.** | `botconsent/approvals/engine.rs:313-339` |
| **Declined** | Terminal refusal; nothing runs. | Consent `Deny` → audited `denied`; approval `Reject`/`RequestChanges` → `Draft` | `botconsent/enforce/resolve.rs:52`, `144-160`, `botconsent/approvals/engine.rs:225-235` |
| **Expired** | Terminal timeout; nothing runs. | Pending entry swept after 300 s; grant expiry. An unanswered request is not audited. | `botconsent/enforce/service.rs:14`, `100-115`, `botconsent/store.rs:44-82` |

### Actor, destination and object version

- Approvals bind `tenant`, `doc_id` and `version_hash`. The actor is the
  server-derived principal, never a request-body field
  (`botconsent/approvals/types.rs:7-26`, `37-47`). The signed decision covers the
  actor, decision, version hash and previous signature
  (`botconsent/approvals/engine.rs:88-107`, `botconsent/approvals/types.rs:176-188`).
- Consent binds the actor (`user_id`, server-derived), `app_id` and
  `action_class`. Its request detail carries command parameters but has no
  destination, object or version field (`botconsent/enforce/service.rs:26-37`,
  `botconsent/enforce/authorize.rs:79-89`). A tool call binds no target: the
  script resolved at run time is the target (`pipeline/tool_exec/direct.rs:27-38`,
  `pipeline/tool_exec/script.rs:130`).
- **Gap:** destination and object version are explicit only in the approvals
  workflow and in the test fixture
  (`scripts/botcheck/src/bin/ui_tests_batch_11/recording_tool_adapter.rs`).

### Changed target, once-only and correlation

- **Changed target re-review.** Approvals refuse a decision whose
  `expected_hash` no longer matches (`version_mismatch`) and move a routed
  record to `Invalidated` when its content changes
  (`botconsent/approvals/engine.rs:166-169`, `342-357`). Consent matches a
  parked allow-once entry only by `(user, app, action_class)` and compares no
  parameters, so a retry naming a different target can still consume it
  (`botconsent/enforce/resolve.rs:168-189`). Tool calls re-run the same gate and
  bind no version.
- **Gap:** changed-target re-review exists for documents, not for consent or
  tool calls. The fixture models it as `target_changed` /
  `requiresReview` (`scripts/botcheck/src/bin/ui_tests_batch_11/recording_tool_adapter.rs`).
- **Once-only application.** Consent consumes the allow-once entry before the
  grant lookup (`consent_gate.rs:73-86`,
  `botconsent/enforce/resolve.rs:168-189`). Approvals refuse a second decision
  by the same actor on a step, publish at most once, and keep a published
  record immutable (`botconsent/approvals/engine.rs:187-190`, `313-339`,
  `botconsent/approvals/types.rs:61-66`). Non-destructive stored consent grants
  intentionally allow repeats. **Gap:** the consent once-only key ignores the
  target.
- **Safe correlation id.** Consent uses a server-generated `request_id` with
  `thread_id` and `run_id`; the audit stores hashes of app and arguments plus a
  redacted view, and the actor is server-derived
  (`botconsent/enforce/authorize.rs:79-89`, `115-132`,
  `botconsent/enforce/service.rs:19-24`). Approvals correlate by approval id
  and the signature chain (`botconsent/approvals/types.rs:176-188`).
  **Gap:** the in-memory pending `detail` holds the parameters, and the audit
  falls back to the raw detail when the caller supplies no redacted `audit`
  view (`botconsent/enforce/blocking.rs:33-36`).

### Content is not a grant

- A suggestion chip carries only its type, tool name and label; the producer
  emits no role or `authorized` flag
  (`botserver/crates/botbasic_comms/src/keywords/add_suggestion/suggestions.rs:144-165`).
  The UI renders the label as text and submits the server-supplied tool name
  (`botui/ui/suite/chat/chat-suggestions.js:12`, `26-34`), and the test asserts
  that the payload carries no authority
  (`scripts/botcheck/src/bin/ui_tests_batch_13/suggestion_authority.rs`).
- The execution gate reads `session_tool_associations`, never the request
  payload (`tool_context.rs:14-30`). Code execution reuses the same association
  (`pipeline/tool_exec/code_exec/gate.rs:41-48`).
- **Gap:** model-supplied tool arguments are injected as plain script variables
  (`pipeline/tool_exec/script.rs:88-111`), and no field records whether an
  argument came from retrieval, import or generation. Each script must enforce
  its own data boundary.

Everything not stated as enforced above is a gap: the five-state model and its
target fields are fixture-only, consent has no changed-target re-review,
target-bound once-only key or completion record, an unanswered expiry leaves no
audit row, and tool arguments carry no provenance.

## Administrator Console

### Dashboard

The governance dashboard at `/suite/governance` provides:

- **Live Metrics**: Real-time WebSocket throughput and token consumption costs grouped by bot and department
- **Kill Switches**: Immediately disable specific bots or revoke external tool access
- **Security Incidents**: Real-time alarms via Server-Sent Events (SSE)
- **Audit Log**: Searchable history of all security events

### Kill Switch

When a bot is disabled via the kill switch:

1. WebSocket connections for that bot are rejected
2. Pending tool executions are cancelled
3. An incident is logged to the audit table
4. Administrators are notified via the dashboard

## Configuration

| config.csv key | Description | Default |
|----------------|-------------|---------|
| `governance-enabled` | Enable governance features | `true` |
| `governance-audit-log` | Enable immutable audit log | `true` |
| `governance-alert-email` | Email for critical alerts | (none) |

## Feature Flag

Enable with `monitoring` feature flag:
```toml
botserver = { features = ["monitoring"] }
```

## Security

- Metric ingestion failures never block bot conversation paths — background threads with bounded channels
- User message content is redacted from monitoring console logs unless detailed auditing is explicitly enabled
- Kill switch fail-safe: DB pool overflow falls back to local file logging

## Related

- [Consent system](../13-ai-os/consent-system.md) — action classes, decisions, scopes and audit
- [Approving what the assistant does](../07-user-interface/consent-prompts.md) — the card and the answers
- [Role-Based Tool Access](./role-based-tools.md) — the `USE TOOL` association the execution gate reads
- [Complete Permissions Reference](./permissions-reference.md) — roles, permissions and endpoint gates
