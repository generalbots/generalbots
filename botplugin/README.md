# General Bots Browser Extension

<p align="center"><img src="../logo.svg" alt="General Bots" width="200"></p>

A professional-grade browser extension for **Firefox** and **Brave**, developed by [generalbots.org](https://generalbots.org), that enhances WhatsApp Web with server-side message processing capabilities and UI improvements.

## Features

- Message Interception: Captures messages before they're sent
- Server Processing: Sends message content to your server for processing
- Message Replacement: Updates the message with processed content before sending
- UI Enhancement: Option to hide the contact list for more chat space
- User-friendly Settings: Simple configuration through the extension popup
- Privacy by default: original-message storage is off by default; no analytics or telemetry is collected
- Matches the General Bots assistant identity: DESIGN-SYSTEM.md tokens, warm paper surfaces, Inter/Fira Sans local fonts and the official GB icon
- Free AI Router: Routes GeneralBots SaaS chats through each person's own free AI providers
  (Kilo Free, Kiro Free, NVIDIA NIM, LLM7.io, FreeAI, Free.ai, Pollinations, OpenRouter free models,
  Groq, Cerebras, Google Gemini and Mistral free tiers, plus any custom OpenAI-compatible API)
- Docs/Sheets/Slides assistant: user-initiated selection actions, spreadsheet helpers, slide
  helpers, editable/read-only fallbacks and a safe clipboard/keyboard shortcut layer on General Bots
  suite apps and compatible office pages (see below)

## Docs, Sheets and Slides assistant

The extension adds a selection assistant to **Docs, Sheets and Slides** on General Bots suite
surfaces (`/suite/docs/`, `/suite/sheet/`, `/suite/slides/` on configured hosts and localhost),
Google Docs/Sheets/Slides document pages, and the `sheets.google.com` / `slides.google.com`
entry points. This is the prioritized Office parity slice from #4798.

### Implemented features

| Feature | Apps | Trigger | Behavior |
|---|---|---|---|
| Selection assistant: Summarize, Improve, Simplify, Fix grammar, Explain, Translate | Docs, Sheets, Slides | Selection chip, floating **Ask General Bots** sidebar, `Alt+Shift+G`, context menus | Sends only the chosen selection when you click an action; shows the result with **Apply to selection** (editable targets) or **Copy result** (read-only targets) |
| Spreadsheet helpers: Explain formula, Generate formula, Clean data | Sheets | Sidebar quick actions | Uses the selected range/cells and active cell context; the assistant returns text or a proposed action, and never silently mutates the sheet |
| Slide helpers: Outline slide, Speaker notes, Translate slide | Slides | Sidebar quick actions | Uses the active slide's title and element text; speaker notes are excluded from the context |
| Per-feature settings | All | Options → AI Settings, toolbar popup toggle | Master office toggle, Docs/Sheets/Slides toggles and translation target language |
| Clipboard/keyboard shortcut layer | All | Native `Ctrl/Cmd+C`, `V`, `X`, `A`, `Z`/`Shift+Z`/`Y`, `S`, `F`; explicit BotPlugin copy/cut/paste actions | Native shortcuts pass through untouched by default (including IME composition, modals and active editors). Only an explicitly armed BotPlugin action intercepts the matching clipboard event; paste can use the user-gesture `paste` event data into the real editable target and otherwise leaves the native paste untouched |
| Safe handshake | All | DOM marker (`data-gb-botplugin="present"`, `meta[name="gb-botplugin"]`), `GB_BOTPLUGIN_READY` `postMessage` with capabilities/shortcut names, and validated same-origin `GB_BOTPLUGIN_REQUEST` | Announces that the extension is present without exposing tokens, credentials or document content; page requests must be same-origin, user-initiated and limited to opening the assistant or clipboard actions with bounded text |

### Privacy and permissions

- No clipboard read API or broad clipboard permission is requested. Copying a result writes to the
  clipboard only after the user presses **Copy result** (with a `copy` event fallback when the async
  clipboard is unavailable). Paste reads `event.clipboardData` only inside an explicitly armed
  BotPlugin paste action triggered by the user's own paste gesture; when the target cannot be
  edited, the event is not cancelled and the app's native paste completes normally.
- No document text is read or sent until the user opens the assistant or invokes an action; no
  content, credentials or tokens are logged.
- The background worker validates the app/action and routes requests to the existing General Bots
  endpoints (`/api/docs/ai`, `/api/sheet/ai`, `/api/slides/ai`) using the configured server URL,
  or the same origin on a General Bots suite page. Stored credentials stay in extension storage
  and are sent only as an Authorization header to that configured server.
- Host access stays scoped to the existing WhatsApp/Free AI hosts plus the office document hosts
  and local suite origins; there is no `<all_urls>` permission.
- Results are announced through a `role="status" aria-live="polite"` region; the panel has
  accessible labels, keyboard focus styles and a close button, and follows the light/dark
  identity tokens with a mobile layout.

### Fallbacks and deferred parity items

- **Read-only selections:** when the host page does not expose an editable DOM target (for example
  canvas-backed editors), Apply is hidden and the panel explains that the result must be copied.
- **AI not configured:** `503 ai_unavailable` and network/HTTP failures produce a visible error
  state and state that nothing was changed. A selection longer than 8,000 characters is refused
  instead of truncated silently.
- **Deferred — automatic inline grammar while typing:** intentionally not enabled because it
  would mutate documents without an explicit action; the explicit Fix grammar action and context
  menu cover the safe workflow.
- **Deferred — comments/mentions/templates/export/import conveniences:** suite-native features
  already cover these; porting them would need broad document metadata permissions and shared
  templates without a clear privacy benefit.
- **Deferred — canvas-only Google Docs/Sheets/Slides mutation and isolated-world GB suite APIs:**
  editable DOM fields, same-origin editor frames, contenteditable surfaces and slide text editors
  are transformed through the real selection; canvas-backed grids/slides and page globals that are
  not reachable from the content script keep the honest copy-only fallback instead of pretending an
  edit happened. Browser UAT for the clipboard layer is tracked with #4800.

## Download

The CI workflow (`.github/workflows/botplugin.yml`) builds and publishes both packages on
pushes to `main` (and on manual dispatch):

| Browser | Package | Download |
|---------|---------|----------|
| Firefox | Firefox add-on package `.xpi` (unsigned CI build) | [general-bots-botplugin-firefox.xpi](https://github.com/generalbots/generalbots/releases/download/botplugin-latest/general-bots-botplugin-firefox.xpi) |
| Brave | Extension bundle `.zip` | [general-bots-botplugin-brave.zip](https://github.com/generalbots/generalbots/releases/download/botplugin-latest/general-bots-botplugin-brave.zip) |
| Checksums | `SHA256SUMS` | [SHA256SUMS](https://github.com/generalbots/generalbots/releases/download/botplugin-latest/SHA256SUMS) |

All builds are also attached to each CI run as the `general-bots-botplugin-firefox-brave`
artifact. Build history: [Browser extension CI](https://github.com/generalbots/generalbots/actions/workflows/botplugin.yml).

### Firefox installation

1. Download and save `general-bots-botplugin-firefox.xpi`.
2. Open `about:debugging#/runtime/this-firefox`.
3. Click **Load Temporary Add-on…** and select the downloaded `.xpi` file.

The CI package is unsigned, so Firefox release builds load it as a temporary add-on.
For a permanent install, sign the package through Mozilla Add-ons (AMO) or use Firefox
Developer Edition/Nightly with signature enforcement disabled.

### Brave installation

1. Download `general-bots-botplugin-brave.zip` and extract it to a folder.
2. Open `brave://extensions/` and enable **Developer mode**.
3. Click **Load unpacked** and select the extracted folder.

## Configuration

1. Click the General Bots icon in your browser toolbar
2. Enter your processing server URL
3. Toggle message processing on/off
4. Toggle contact list visibility

## Free AI Router

The extension can act as a per-user router for free AI providers on GeneralBots SaaS chats.
The server uses one generic `Free AI` provider; the extension holds the provider adapters and
credentials, and announces the available models to the server.

1. In General Bots web, open **Settings → AI accounts → Free AI** and click **Connect**.
   Copy the pairing code shown there.
2. Pair by code from the extension toolbar popup or **Advanced / Options → Connection → Free AI Router (botplugin)**:
   paste the pairing code shown in the web app and click **Pair by code**. The extension
   receives its session token automatically (the manual token field remains as a fallback).
3. Enable the providers you use and fill in their keys/credentials:
   - **Kilo Free**: keyless `:free` gateway models (`openrouter/free`,
     `nvidia/nemotron-3.5-lightning:free` verified keyless on 2026-12-21).
   - **Kiro**: paste the token JSON from Kiro CLI (`access_token`, `refresh_token`,
     optional `profile_arn`, or Builder ID `client_id`/`client_secret`; a raw social refresh token also works).
   - **NVIDIA NIM**: `nvapi-...` key from build.nvidia.com.
   - **LLM7.io**: optional token; `default` answered keyless on 2026-12-21 (Bearer unused).
   - **FreeAI (freeai.com)**: token; models such as `auto/coding:free`.
   - **Free.ai**: optional `sk-free-...` key; `auto` answered keyless on 2026-12-21 (Bearer unused).
   - **Pollinations**: optional key; current `openai-fast` alias returned HTTP 400 on
     2026-12-21, so it is not preselected.
   - Fresh profiles preselect only the verified keyless routes. An explicit opt-out,
     Clear or Disconnect persists and is not repopulated by upgrades or reloads.
   - **OpenRouter, Groq, Cerebras, Gemini, Mistral**: free-tier API keys.
   - **Custom**: any OpenAI-compatible base URL, key and model list.
4. Save. In the chat model picker choose **Free AI → Auto** (or a specific provider/model),
   and in **Settings → AI accounts → Free AI → models** switch on the models you want in the menu.
   The extension connects to `/ws/free-router` on the General Bots server and executes
   requests from this browser, so each person spends only their own free quota/keys.

Credentials stay in local extension storage in the browser; the server stores only the linked
account status and the model catalog announced by the extension.

## Server API Requirements

Your server endpoint should:

1. Accept POST requests with JSON payload: `{ "text": "message content", "timestamp": 1621234567890 }`
2. Return JSON response: `{ "processedText": "updated message content" }`

## License

This project is licensed under the [MIT License](LICENSE) - see the LICENSE file for details.

## Contributing

Contributions are welcome! Please feel free to submit a Pull Request.

## Contact

For support or questions, please contact [generalbots.org](https://generalbots.org).
