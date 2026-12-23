# BASIC syntax and examples 🟡 BETA

[Registrations and aliases](./generated/index.md) · [Grammar](./generated/grammar-summary.md) · [Dialog signatures](./generated/dialog.md)

## Keyword categories

- **Core:** [TALK](./keyword-talk.md), [HEAR](./keyword-hear.md)
- **Context:** [SET CONTEXT](./keyword-set-context.md), [USE KB](./keyword-use-kb.md)
- **Memory:** [GET/SET BOT MEMORY](./keyword-get-bot-memory.md), [GET/SET USER MEMORY](./keyword-get-user-memory.md)
- **Data:** [GET](./keyword-get.md), [SAVE](./keyword-save.md), [FIND](./keyword-find.md)
- **HTTP:** [POST](./keyword-post.md), [PUT](./keyword-put.md), [DELETE](./keyword-delete-http.md)
- **Files:** [READ](./keyword-read.md), [WRITE](./keyword-write.md), [UPLOAD](./keyword-upload.md)

## Dialog example

~~~basic
TALK "What is your name?"
HEAR name
TALK name
~~~

## Scripts and templates

- [API Possibilities](./api-possibilities.md)
- [RUN PYTHON / RUN JAVASCRIPT / RUN BASH](./keyword-run-code.md)
- [SWITCH](./keyword-switch.md)
- [Face API Keywords](./keyword-face-api.md)
- [GOTO Keyword](./keyword-goto.md)
- [Complete Keyword Reference](./keyword-reference-complete.md)
- [START MEET / JOIN MEET Keywords](./keyword-start-meet.md)
- [SYNCHRONIZE](./keyword-synchronize.md)
- [KB Statistics Keywords](./keywords-kb-statistics.md)
- [Media & Messaging Keywords](./keywords-media.md)
- [Enrollment Tool Example](./template-enrollment.md)
- [start.bas Template](./template-start.md)
- [generate-summary.bas Template](./template-summary.md)
- [Data Sync Tools](./tools-data-sync.md)
- [Default Template](./templates/default.md)
- [Sales Pipeline Template](./templates/sales-pipeline.md)
- [ERP Template](./templates/erp.md)
- [MODEL ROUTE Keywords](./keyword-model-route.md)
- [USE MCP](./keyword-use-mcp.md)
- [GPIO & IoT Keywords (not implemented)](./keywords-gpio.md)
- [Lead Scoring Keywords](./keywords-lead-scoring.md)
## Related

- [Multi-agent orchestration](../05-multi-agent/) — what the scripts are driving
- [Production readiness](../10-configuration-deployment/production-readiness.md) — running scripts in production
- [Custom keywords](../02-architecture-packages/custom-keywords.md) — adding new verbs to the language
