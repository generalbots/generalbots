# BASIC and Automation Tools 🟡 BETA

This chapter used to print a feature matrix for Zapier, n8n, Make and Power
Automate. Those products change on their own release cycle, nothing in this
repository pins their capabilities, and a comparison here would be marketing
rather than documentation. This page instead states what General Bots BASIC
provides and names the code that provides it.

## What BASIC provides

| Task | Mechanism | Authority |
|---|---|---|
| HTTP calls | `GET`, `POST`, `PUT`, `PATCH`, `DELETE HTTP`, `SET HEADER` | `botbasic_comms`, `botbasic_core` |
| Webhook entry | `WEBHOOK` compiler directive registers an HTTP trigger | `botbasic_compiler/src/preprocess_basic.rs` |
| Scheduling | `SET SCHEDULE` accepts a 5- or 6-field cron expression or natural language | `botbasic_system/src/keywords/set_schedule.rs` |
| Table triggers | `ON UPDATE OF` directive | `botbasic_compiler/src/preprocess_basic.rs` |
| Email entry | `ON EMAIL "<address>"` runtime keyword | `botbasic_comms/src/keywords/on_email/registration.rs` |
| Change entry | none; `ON CHANGE` is only an unused `Directive` enum variant | `botbasic_compiler/src/basic_errors.rs` |
| Third-party APIs | integration catalog seeds plus `botintegrations` adapters | `botserver/src/apps/integration_catalog/` |
| LLM tools | `PARAM` / `DESCRIPTION` headers, activated with `USE TOOL` | `botbasic_compiler/src/tool_parsing.rs` |
| Durable run journal | `ORCHESTRATE WORKFLOW`, `STEP …` | `botbasic_ai/src/keywords/orchestration.rs` |

The trigger directives are mutually exclusive in one script: the compiler
rejects a file that declares more than one of `SET SCHEDULE`, `ON UPDATE OF`,
`WEBHOOK` and `ON EVENT`. `USE WEBSITE` coexists with any of them. The
`Directive` enum still has `OnEmail`/`OnChange` variants, but the preprocessor
never inserts them, so `ON EMAIL FROM` and `ON CHANGE` are neither consumed nor
included in that conflict check.

## What it does not provide

- **No visual flow editor for these triggers.** The script is the automation.
- **No step dispatcher.** `STEP` records progress in `workflow_executions`; it
  does not launch the named bot or action, and the restart path only logs.
- **No promise of a connector count.** The catalog is generated from the seeds
  and the adapter registry; the per-provider pages carry the real status.

If you need to compare costs or feature depth with another product, do it
against that product's current documentation, not against a table in this book.

## Where the owner page is

The maintained version of this material is
[Basic runtime](/dev/en/04-assistant-ai/basic-runtime.html).
