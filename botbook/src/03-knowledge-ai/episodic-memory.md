# Episodic Memory

Episodic memory compacts a long conversation by summarizing older messages so
the model prompt stays inside its context window. It is separate from
retrieval (`rag-mode`) and from user memory in `botmemory`.

## What runs

`botllm/src/episodic_memory.rs` starts a scheduler 30 seconds after boot and
runs it every 60 seconds. For each active session it reads two settings:

| Setting | Default | Effect |
|---|---|---|
| `episodic-memory-threshold` | `0` (disabled) | Messages since the last summary before compaction runs |
| `history-limit` | `10` turns in Settings → Knowledge | Recent messages kept in full detail |

When the threshold is positive and the session has enough messages since the
last `episodic`/`compact` marker, the scheduler summarizes the older messages
through the configured model and stores the result as a message with role
`episodic` and message type 9. The original messages are not deleted; they are
excluded from the active prompt.

## What the other keys do

The config importer maps `episodic-memory-enabled`, `episodic-memory-history`,
`episodic-memory-model` and `episodic-memory-threshold` to Settings →
Knowledge. Of those, the live scheduler reads only the threshold (plus
`history-limit`). The `botbasic_ai` `EpisodicMemoryManager`
(`episodic_memory/from_config.rs`) also accepts `episodic-memory-max-episodes`,
`episodic-memory-retention-days` and `episodic-memory-auto-summarize` when it is
handed a config map, but nothing calls it; `conversation_episodes` and its SQL
are not wired into a route or a turn.

## Behavior and limits

- The first pass is delayed 30 seconds after boot; later passes run every 60
  seconds.
- A session already being compacted is skipped, and a session with no new
  messages after the last summary is skipped.
- If the model call fails, the summary is stored as `EPISODIC MEMORY: ` with an
  empty body; the turn is not failed.
- Setting the threshold to `0` disables compaction for that bot. A negative
  value is ignored.
- There is no retention job, episode cap or cross-session recall in this path;
  those belong to the unused helper.

See [Memory](./../07-user-interface/apps/memory.md) for the user-memory app.
