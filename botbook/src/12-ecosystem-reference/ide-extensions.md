# IDEs 🟡 BETA

General Bots ships its own editing surfaces inside the desktop shell. There is
no external editor extension, no language server and no debugger. The two
surfaces below are the whole surface; the repository also ships no editor
package or BASIC grammar.

## Editor

The Editor app (`botui/ui/suite/editor.html`) is a browser editor built on the
local lightweight `editor/vendor/editor-engine.js` surface. Its root is the
**editor workspace** (`/tmp/gb-editor/<bucket>` inside the server, or
`EDITOR_WORKSPACE`), not the whole Drive; a path guard keeps a request inside
that root.

| Capability | Behaviour |
|---|---|
| File tree | the workspace root, populated only when the editor opens with a project context |
| Language mode | follows the extension (`.js`, `.html`, `.css`, `.rs`, `.json`, `.md`); everything else is plain text |
| CSV | switches from the code surface to a table editor |
| Save / Save as | writes through `/api/editor/file/{path}`; Save as is a server-rendered dialog |
| Undo / redo | session-level server actions |
| Format | pretty-prints valid JSON; other content is returned unchanged |
| Magic | sends the buffer to `/api/editor/magic` and shows a review panel; applying the suggestion is manual |

The registry description says "with git integration", but no git reference
exists in the editor front-end. Use the Terminal or the Vibe Source Control
flow. There is no configurable-font setting.

## Terminal

The Terminal app (`botui/ui/suite/terminal/terminal.html`) is a browser shell
built on xterm.js, attached to a **VM** — never the botserver host.
`POST /api/terminal/create` refuses a session without a container and only
allows the caller's agent workspace or a project VM the caller can access.
Tabs, a VM picker, Clear and Find are the UI; the API is `create`, `list`,
`kill` and the `ws` stream.

## External editors

A `.bas` file is plain text, so any external editor can edit it. No editor
package, grammar or language server is shipped, so syntax highlighting and
completion must be configured in the external editor itself.

| Extension | File type | Purpose |
|---|---|---|
| `.bas` | BASIC script | Dialog logic |
| `.gbdialog` | Dialog package | Contains `.bas` files |
| `.gbkb` | Knowledge base | Document collections |
| `.gbot` | Bot configuration | Contains `config.csv` and prompts |
| `.gbtheme` | Theme package | CSS themes |
| `.gbai` | Bot package | Root container |

## Debugging without a debugger

A BASIC script runs to completion inside a run. The durable diagnosis is the
run record: state, tool-call count, last tool and the error text
(`GET /api/vibe/run/:run_id`). For a script that fails while being written, the
compile-time transform dump sits next to the runtime dumps; there is no stack
of debugger frames to step through.

## See also

- [Terminal](./dev-tools/terminal.md)
- [Editor](./dev-tools/editor.md)
- [BASIC scripting](../04-basic-scripting/basics.md)
