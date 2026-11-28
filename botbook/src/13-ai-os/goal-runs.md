# Goal Runs

A goal run advances one key result by bounded checkpoints until the target is reached or the budget is spent.

![The developer build path](../assets/guides/dev-map.svg)

## Checkpoints

| Field | Role |
|---|---|
| `interval_seconds` | Time between checkpoints |
| `step_value` | Fixed increment when no instruction is supplied |
| `checkpoints` | Checkpoints already taken |
| `last_value`, `target_value` | Current and target progress |

With an `instruction` and a configured LLM, the model chooses each increment
instead of `step_value` (`core/bot/runs/goal_agent.rs`). The instruction is
persisted on the run row (migration `6.8.10-goal-run-instruction`), so a resumed
run keeps its agent steps.

The runner is bounded by `MAX_CHECKPOINTS = 200` in `goal_runner.rs`; no
background task outlives that budget.

## Pause and resume

1. `POST /api/goals/runs/:id/pause` sets the run to `paused`.
2. The runner exits at its next checkpoint, because `advance` refuses a non-running run.
3. The checkpoint count is frozen while paused.
4. `POST /api/goals/runs/:id/resume` returns the run to `running`, resets `next_checkpoint_at` and restarts with the same instruction and the remaining budget.
5. Counting continues from the paused value.

## Surfaces

| Surface | Behaviour |
|---|---|
| Goals app → Runs | Status, progress, checkpoints, interval and last value for the period's objectives, with Pause / Resume / Stop; polls every 10 s while visible |
| API | `/api/goals/runs` is the source of truth used by agents and by the Goals app |

## Verification

1. Create a run for a key result and let it take two checkpoints.
2. Pause it and wait for two interval periods; the checkpoint count must stay unchanged.
3. Resume it; the count must continue from the paused value with the same instruction.
4. Leave a run to the budget; it stops at `MAX_CHECKPOINTS` rather than running forever.

## Related

- [Adaptive Automations](./automations.md) — schedules that trigger work.
- [AI and LLM Integration](../03-knowledge-ai/ai-llm.md) — where the model is configured.
