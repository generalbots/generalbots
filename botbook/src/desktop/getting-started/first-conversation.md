# First Conversation 🟡 BETA

This page takes a new user from an open chat window to a first answer and shows which bot files supply that answer.

![The four BotBook guides: this page follows the GB Lite path from a first question.](../../assets/guides/guide-map.svg)

## Just Start Talking

1. Open the suite at `http://localhost:3000` and select the bot.
2. Type a short question in the composer.
3. Press **Enter**. The answer appears as it is written.
4. Ask a follow-up in the same thread, or start a new chat.

The button labels and the window come from the suite UI. This page names no model.

## How It Works

The answer is built from the bot's files. The table names where each input lives.

| Input | Folder | Authority |
|---|---|---|
| Documents | `{bot}.gbkb/` | drive-owned files, picked up by `drive_monitor` |
| Tools | `{bot}.gbdialog/` | `.bas` files compiled from the bot's repository or Drive work dir |
| Channel prompts | `{bot}.gbot/` | `PROMPT-{CHANNEL}.md`; without it the generic fallback prompt is used |
| Configuration | `{bot}.gbot/config.csv` | bot settings such as `history-limit` |

Bots live in Drive buckets, not in the local `work/` folder.

### Drop Documents in `.gbkb/`

1. Put PDF, Word or text documents in the bot's `.gbkb/` folder in Drive.
2. Wait for the drive monitor to reload the change.
3. Ask a question covered by the document.

The retrieval configuration lives in `botserver/src/core/bot/kb_context/`. This page names no chunk size, rank count or embedding model.

### Create Tools as `.bas` Files

1. Create a `.bas` file in the bot's `.gbdialog/` folder.
2. Declare each input with `PARAM` and describe the file with `DESCRIPTION`. The compiler parses both.
3. Use `TALK` for the reply.
4. For a git-owned bot, commit the script in the bot's repository; a Drive-only copy is archived on the next sync.

```basic
PARAM topic:string DESCRIPTION "The topic to record"
DESCRIPTION "Records a short note"
TALK "Noted: " + topic
```

### The LLM Does Everything Else

The assistant reads the prompt, the relevant documents and the available tool descriptions, then writes the reply. It can call a tool from the conversation. No separate intent table or dialog state machine is required.

## Real Example Conversation

The exchange below shows the *shape* of a conversation, not a guaranteed wording.

| Turn | What happens |
|---|---|
| User asks about a document | Retrieval uses the bot's `.gbkb/` content |
| User asks for an action | A tool whose description matches is called |
| User asks a follow-up | The thread continues with the same session |

## The Magic Formula

Documents in `.gbkb/`, tools in `.gbdialog/` and prompts in `.gbot/` are the inputs. The assistant writes the answer from them.

## Creating Your First Bot

1. Create the folder prefixes in Drive: `{bot}.gbot/`, `{bot}.gbdialog/` and `{bot}.gbkb/`.
2. Add `PROMPT-WEB.md` to `.gbot/` so the channel has its own prompt.
3. Add a `.bas` tool to `.gbdialog/` if the bot must act.
4. Add documents to `.gbkb/` if the bot must answer from them.
5. Let the drive monitor register the bot, then open it in chat.

## No Programming Required

A tool is declared with `PARAM` and `DESCRIPTION`; it is not a hand-written decision tree. `TALK` emits the answer. A bot with no tools still answers from its prompt and documents.

## What Can You Build?

| Goal | Documents in `.gbkb/` | Tool in `.gbdialog/` |
|---|---|---|
| Answer product questions | Product manuals | Optional lookup tool |
| Handle leave requests | Policies | A request tool |
| Explain a course | Course material | An enrolment tool |

These are input combinations, not promised outcomes.

## Advanced Features

### Dynamic Tool Loading

`start.bas` runs once per session on connect. Use `ADD_SUGGESTION` there for the first questions. Tools in `.gbdialog/` are discovered from their declarations.

### Multi-Language Support

The channel prompt and tool descriptions guide the language of the answer. This page does not promise a set of supported languages.

### Context Awareness

The thread keeps earlier turns. The `history-limit` bot setting governs how much history is sent; its default is 10 turns in `botserver/src/core/bot/pipeline/history.rs`.

## Tips for Success

- Put related documents in separate folders under `.gbkb/`.
- Give each tool a `DESCRIPTION` that states when it applies.
- Keep the channel prompt in `.gbot/` next to the tool it governs.
- Do not edit the `work/` folder; it is a materialization target.

## Next Steps

- [Quick Start](./quick-start.md) — run the stack.
- [Sessions and Channels](./sessions.md) — how a thread is kept.
- [Talk to the assistant — GB Lite guide](../../lite/02-assistant.md).

## Related

- [Quick Start](./quick-start.md)
- [Talk to the assistant — GB Lite guide](../../lite/02-assistant.md)
