# Editor

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/editor-screen.svg" alt="Editor Interface Screen" width="960" height="600"></div></figure>

The suite's file and code editor, built on Monaco. It opens the workspace files
the assistant edits through chat, so a person can review a change before it is
committed or deployed. It is a developer tool (registry `category: "dev"`), which
is why this page lives in the reference chapter.

Authority: `botui/ui/suite/editor.html`, `botui/ui/suite/js/editor.js`,
`botui/ui/suite/editor/modules/`, and `botserver/crates/boteditor/src/`.

## What it does

| Capability | Behaviour |
|---|---|
| **Workspace file tree** | lists the files of the project's dev-VM workspace; the tree is populated only when the editor is opened with a project context |
| **Language mode** | Monaco picks the grammar from the extension (`.js`, `.html`, `.css`, `.rs`, `.json`, `.md`), everything else is plain text |
| **CSV editing** | CSV files switch from Monaco to a table editor |
| **Save** | writes back through `/api/editor/file/{path}`; **Save as** opens a server-rendered dialog |
| **Undo / redo** | session-level server actions |
| **Format** | pretty-prints a JSON document; other content is returned unchanged |
| **AI review** | **Magic** sends the current buffer to `/api/editor/magic` and shows improved code, an explanation and suggestions in a panel |
| **Shared project text editing** | **Edit together** joins a file’s shared session. Participants see recent edits, their local sync state, and the names of others in the session. |

Formatting is not a general formatter: `handle_format`
(`boteditor/src/handlers/edits.rs:43-58`) only re-serialises valid JSON and
otherwise returns the input, HTML-escaped.

## Edit one project file together

Open a project file and select **Edit together** to join its session. A project
developer can edit a supported UTF-8 text file. A project viewer can follow the
current shared text. Shared editing saves acknowledged changes to the workspace.

If the connection drops, you can keep editing. The Editor reconciles independent
changes when the connection returns. If changes overlap, compare your text with
the **Shared version**, then use that version or sync your reviewed text. Undo
and Redo act on your edits and leave other participants’ work in place. If a file
moves or access ends, use **Recovery** to review the unsent draft when local
recovery is available.

## Where the files come from

The editor does not browse the whole Drive. Its root is the editor workspace
(`boteditor/src/handlers/mod.rs:82-96`): `/tmp/gb-editor/<bucket>` inside the
server, or `EDITOR_WORKSPACE` when set. Paths are resolved against that root by
a path guard, so a request cannot climb out of it. Drive enters only through the
explicit Drive actions — saving a CSV, or the Vibe project flow, which call
`/api/files/*`. Treat the editor as "the workspace the agent uses", not as a
Drive client.

## HTTP surface

`boteditor/src/routes.rs:11-18`:

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/editor/files` | list the workspace root |
| GET/POST | `/api/editor/file/{path}` | read or write one file |
| POST | `/api/editor/save` | save through the server-rendered dialog |
| GET | `/api/editor/save-as` | the "save as" dialog fragment |
| POST | `/api/editor/undo`, `/api/editor/redo` | session history |
| POST | `/api/editor/format` | JSON pretty-print |
| POST | `/api/editor/magic` | LLM review of the buffer |

## Not implemented

| Claim that appears elsewhere | Reality |
|---|---|
| Git integration | the registry description says "with git integration", but there is no git reference anywhere in the editor front-end; use the Vibe git dialog or the [Terminal](./terminal.md) |
| Configurable code fonts (JetBrains Mono, Fira Code, …) | no font setting exists in the editor UI |
| Applying the AI suggestion automatically | Magic shows a result panel; applying it to the buffer is manual |

## Related

- [Terminal](./terminal.md) — the shell for work the editor does not cover
- [Vibe API](../../08-rest-api-tools/generated/api-vibe.md) — the project and Source Control flows around the workspace
- [Designer API](../../08-rest-api-tools/designer-api.md) — the visual app builder
- [Drive](../../07-user-interface/apps/drive.md) — the file store the workspace is published to
