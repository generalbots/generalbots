# Adaptive Automations

Two schedule kinds coexist: classic cron scripts and agent schedules that store a goal in natural language.

![The developer build path](../../assets/guides/dev-map.svg)

| Kind | Source | At fire time |
|---|---|---|
| Classic cron | `.gbdialog/schedulers/*.bas` | Runs the script unchanged |
| Agent schedule | Goal text on the schedule row | Plans against current data, runs tool steps, verifies the result against the objective, merges parallel forks and reports |

## Delivery loop

1. The run ends and its outcome is recorded.
2. The owner is notified by email and/or SMS as configured per schedule; failures are notified too.
3. Retries and delivery status are persisted on the run row.
4. The run appears in **Automations** with a per-step checklist.

## API

| Method and path | Purpose |
|---|---|
| `GET\|POST /api/automations/schedules` | List or create schedules |
| `PUT\|DELETE /api/automations/schedules/{id}` | Update or remove one schedule |
| `POST /api/automations/schedules/{id}/run` | Trigger a run |
| `GET /api/automations/runs` | List runs |
| `POST /api/automations/runs/{id}/cancel` | Cancel a run |
| `GET /api/automations/runs/{id}/events` | SSE stream; Bearer header or `?token=` |

The `automations` feature in `botserver/Cargo.toml` pulls in `botautomation`,
`llm` and `cache`. These routes are registered by that crate and are absent
when the feature is off.

## Related

- [Goal Runs](./goal-runs.md) — the bounded runner behind a long-horizon objective.
- [Agent Mode & Snapshots](./agent-mode.md) — the workspace the tool steps run in.
