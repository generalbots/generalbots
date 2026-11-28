# Workspace Tabs

With tabs enabled, the chat surface gains a browser-style strip in which conversations, history items and apps live in renamable, persistent tabs.

![The developer build path](../../assets/guides/dev-map.svg)

| Step | Behaviour |
|---|---|
| Open | A sidebar context menu opens a history item in a new tab |
| Own | Each tab owns its own `session_id` |
| Route | WebSocket frames are multiplexed with a `tabId` field; unread badges update per tab |
| Persist | Local store `gb.tabs.v1` is mirrored server-side through `GET\|PUT /api/user/workspace/tabs` |

## Limits

| Setting | Behaviour |
|---|---|
| Default | Tabs stay off |
| Enable | The tab picker, opening history into a tab, or `?tabs=1` activates the shell |
| Classic path | With a single default tab the payloads are byte-identical to the classic interface |

## Related

- [Agent Mode & Snapshots](./agent-mode.md) — the workspace a tab can own.
- [Unified Settings](./unified-settings.md) — the shell that hosts the tab strip.
