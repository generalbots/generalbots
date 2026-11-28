# LLM-Assisted Attendant Features 🟡 BETA

The attendant's LLM assist features are five independently enabled switches read from `config.csv` by `botattendance/src/llm_assist_config.rs`.

![Developer guide map](../../assets/guides/dev-map.svg)

## Features

| Key in `config.csv` | Flag set | Purpose |
|---|---|---|
| `attendant-llm-tips` | `tips_enabled` | Real-time tips for the attendant. |
| `attendant-polish-message` | `polish_enabled` | Rewrite an agent message before sending. |
| `attendant-smart-replies` | `smart_replies_enabled` | Suggest replies to the attendant. |
| `attendant-auto-summary` | `auto_summary_enabled` | Summarise a conversation for handoff. |
| `attendant-sentiment-analysis` | `sentiment_enabled` | Classify the customer's sentiment. |

Two optional keys supply personality context: `bot-description` (also `bot_description`) and `bot-system-prompt` (also `system-prompt`).

## Configuration

`LlmAssistConfig::from_config` looks for `{bot_id}.gbai/config.csv` under the work path, falling back to a root `config.csv`, and returns defaults when neither exists. Each feature key is compared case-insensitively to `true`.

```csv
attendant-llm-tips,true
attendant-smart-replies,true
attendant-auto-summary,true
attendant-polish-message,false
attendant-sentiment-analysis,false
bot-description,Support assistant
```

## Selective Enablement

Each flag is independent. Disabling a feature removes its generation path; it does not disable the attendant queue itself.

## Web Attendant Console

The console shows the enabled surfaces: suggested replies, a polish action, tips notifications and summaries. Which controls appear follows the configuration above.

## Bot Personality Integration

`bot-description` and `bot-system-prompt` are passed as context so generated tips and replies match the bot's described role.

## Limits

- No flag has a documented default of `true` in the reader; absent keys leave the struct default.
- An unconfigured or failing LLM cannot produce a tip, reply, polish or summary.
- These flags do not change queue routing or the transfer mechanism.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Transfer to Human](./transfer-to-human.md) - Bot-to-human handoff
- [Attendance Queue](../../admin/channels/attendance-queue.md) - Queue configuration
- [Attendant app](../../desktop/interface/apps/attendant.md) - Console surface
