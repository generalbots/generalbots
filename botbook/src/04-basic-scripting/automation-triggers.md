# Automation triggers and actions

| Task | Mechanism | Authority |
|---|---|---|
| HTTP calls | `GET`, `POST`, `PUT`, `PATCH`, `DELETE HTTP`, `SET HEADER` | `botbasic_comms`, `botbasic_core` |
| Webhook entry | `WEBHOOK` compiler directive registers an HTTP trigger | `botbasic_compiler/src/preprocess_basic.rs` |
| Scheduling | `SET SCHEDULE` accepts a 5- or 6-field cron expression or natural language | `botbasic_system/src/keywords/set_schedule.rs` |
| Table triggers | `ON UPDATE OF` directive | `botbasic_compiler/src/preprocess_basic.rs` |
| Email entry | `ON EMAIL "<address>"` runtime keyword | `botbasic_comms/src/keywords/on_email/registration.rs` |
| Event | `ON EVENT` registers the current script for a named event | `botbasic_compiler/src/preprocess_basic.rs` |
| Third-party APIs | integration catalog seeds plus `botintegrations` adapters | `botserver/src/apps/integration_catalog/` |
| LLM tools | `PARAM` / `DESCRIPTION` headers, activated with `USE TOOL` | `botbasic_compiler/src/tool_parsing.rs` |
| Durable run journal | `ORCHESTRATE WORKFLOW`, `STEP …` | `botbasic_ai/src/keywords/orchestration.rs` |

See [BASIC registrations](./generated/index.md) and [connector actions](../06-channels/connectors/index.md).
