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
| Selection assistant: Summarize, Improve, Simplify, Fix grammar, Explain, Translate | Docs, Sheets, Slides | Selection chip, floating **Ask General Bots** sidebar, `Alt+Shift+G`, right-click **Correct Grammar with AI** / **Translate with AI** | Sends only the chosen selection when you click an action or context menu; shows the result with **Apply to selection** (editable DOM targets, undo-safe insertion only) or **Copy result** (read-only or canvas-backed targets). Both context-menu actions route to the same `/api/docs/ai`, `/api/sheet/ai` and `/api/slides/ai` endpoints for Docs, Sheets and Slides |
| Spreadsheet helpers: Explain formula, Generate formula, Clean data | Sheets | Sidebar quick actions | Reads the active range/cells from the suite page through a validated same-origin MAIN-world provider; returns text or a proposed action and never silently mutates the sheet |
| Slide helpers: Outline slide, Speaker notes, Translate slide | Slides | Sidebar quick actions | Reads the active slide title and non-note text through the same validated suite provider; speaker notes are excluded from the context |
| Per-feature settings | All | Options → AI Settings, toolbar popup toggle | Master office toggle, Docs/Sheets/Slides per-app toggles (booted per app), translation target language; controls expose accessible labels and localized status feedback |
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
  endpoints (`/api/docs/ai`, `/api/sheet/ai`, `/api/slides/ai`). On General Bots suite pages it
  calls the same origin with the browser's same-origin session cookie (`credentials: "include"`),
  reads the JS-readable double-submit `csrf_token` cookie (or `csrf-token` meta) through the page
  content script/isolated scripting fallback, sends it as `X-CSRF-Token`, and does not attach the
  extension's stored token. A `403 csrf_validation_failed` response triggers one token refresh
  retry and otherwise shows an honest localized session-token-expired status instead of claiming
  the user is signed out. On Google and external pages it uses the configured server URL and sends
  the configured token only as an `Authorization: Bearer` header. Other HTTP 401/403 responses
  show a localized sign-in/configure-token status; 503/network errors keep their own messages.
  No office action mutates the document or credentials.
- Host access stays scoped to the existing WhatsApp/Free AI hosts plus the office document hosts
  and local suite origins; there is no `<all_urls>` permission. The added `scripting` and
  `webNavigation` permissions only drive the narrow suite provider injection on allowlisted
  `/suite/sheet/` and `/suite/slides/` URLs.
- Results are announced through a `role="status" aria-live="polite"` region; the panel and
  options/popup switches have accessible labels, keyboard focus styles and a close button. The
  panel applies the identity token dark set under `prefers-color-scheme: dark` only on its own
  root element, without setting attributes or theme state on the host page. Office options and
  popup strings are localized in the 10 extension locales; extension-wide labels (context-menu
  titles and fallbacks, office target-language options, popup office labels) live in
  `_locales/<locale>/messages.json` (`default_locale: en`) and are read with
  `chrome.i18n.getMessage`, keeping English fallbacks when a lookup is unavailable.

### Supported surfaces, auth and fallbacks

- **Supported mutation surface:** DOM text fields, textareas, contenteditable ranges and
  same-origin editor frames. Apply uses native range replacement (`setRangeText`) or the browser's
  undo-capable `execCommand("insertText")`. If undo-safe insertion is unavailable, nothing is
  mutated and the panel shows a localized non-undoable/copy-only status instead of claiming the
  edit succeeded or telling you to use undo.
- **Suite Sheets/Slides context:** suite pages inject a narrow MAIN-world provider scoped to
  `/suite/sheet/` and `/suite/slides/` that answers explicit same-origin requests for the active
  range/cells or slide title/body. Origin, source, request shape and size are validated, known
  fields only are copied and speaker notes are excluded. Because some Chromium/Brave builds ignore
  a manifest-declared `world: "MAIN"` content script, the background worker also injects the same
  files with `chrome.scripting.executeScript({ world: "MAIN" })` on committed suite navigations
  (and on demand when the content script reports the provider missing); the provider is
  idempotent and announces readiness without exposing content. If the provider is still
  unavailable, suite Sheets/Slides fall back to a localized selection-unreadable, copy-only state
  instead of falsely saying nothing is selected.
- **Google canvas limits:** Google Docs/Sheets/Slides render much of their content in canvas-like
  editors that do not expose DOM selections or suite globals. Where the page provides no readable
  DOM selection, the panel shows the localized selection-unreadable, copy-only fallback; use the
  context menu on selected text or copy text manually. Full inline Google canvas mutation is not
  implemented.
- **Suite host allowlist and custom origins:** suite content scripts match the allowlisted General Bots
  hosts `*.generalbots.org`, `*.generalbots.com` and `*.pragmatismo.com.br`, plus `localhost` and
  `127.0.0.1` on any port. A custom self-hosted General Bots origin outside that allowlist is not
  injected dynamically; adding it requires updating the extension manifest matches (and host
  permissions) and rebuilding/reloading the extension. This avoids dynamic-registration broad host
  access while documenting the exact scope.
- **Read-only selections:** when the host page does not expose an editable DOM target (for example
  canvas-backed editors), Apply is hidden and the panel explains that the result must be copied.
  Google Docs/Sheets/Slides hidden event-target fields (for example `docs-texteventtarget`) are
  never treated as editable document targets, so the panel stays copy-only instead of claiming an
  Apply that cannot change the document.
- **AI/auth errors:** `503 ai_unavailable`, `401`/`403` sign-in/token requirements, CSRF/session
  token failures (`csrf_required`) and network/HTTP failures produce visible localized error
  states and state that nothing was changed. A selection longer than 8,000 characters is refused
  instead of truncated silently. Configure the server URL and token in the extension popup/Advanced
  options for Google and external pages; suite pages use your existing browser sign-in plus the
  same-origin CSRF token.
- **Deferred — automatic inline grammar while typing:** intentionally not enabled because it
  would mutate documents without an explicit action; the explicit Fix grammar action and context
  menu cover the safe workflow.
- **Deferred — comments/mentions/templates/export/import conveniences:** suite-native features
  already cover these; porting them would need broad document metadata permissions and shared
  templates without a clear privacy benefit.
- **Deferred — canvas-only Google Docs/Sheets/Slides mutation:** direct editing of canvas-backed
  Google editors and arbitrary non-suite page APIs remains unsupported; those editors keep the
  honest localized copy-only/unreadable fallback. Browser UAT for the clipboard layer is tracked
  with #4800.
- **Deferred — suite page-side clipboard request helper:** the extension receiver validates
  same-origin, source, shape and user-gesture for `GB_BOTPLUGIN_REQUEST` actions (`open` and
  clipboard copy/cut/paste with bounded text), and the shared suite bridge handles presence/ping and
  install-suggestion dismissal. A first-class suite helper that originates those clipboard requests
  from page scripts is not shipped yet; pages must not bypass the receiver validation.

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

### Local validation and packaging

The same offline validation and deterministic packaging used by CI can be run without a browser:

```bash
# Validate sources and write general-bots-botplugin-firefox.xpi,
# general-bots-botplugin-brave.zip and SHA256SUMS to an output directory
./scripts/build-botplugin.sh --out ~/.cache/vibe/tmp/botplugin-dist
(cd ~/.cache/vibe/tmp/botplugin-dist && sha256sum -c SHA256SUMS)

# Full offline packaging/static smoke test (manifest, files, locale keys,
# load order, MAIN-world provider, options/popup accessibility, hygiene,
# deterministic archives and tamper negative controls)
node scripts/tests/issue_4798_4800_botplugin_packaging_offline.js
```

`scripts/build-botplugin.sh` validates the MV3 manifest JSON, every referenced
manifest/page/asset file, JavaScript syntax, all 10 office catalogs and all 10
extension `_locales` message catalogs (key parity and non-blank messages), and
rejects `clipboardRead`, `clipboardWrite` and broad host permissions such as
`<all_urls>`. It normalizes file modes and timestamps and sorts archive entries,
so repeated builds produce byte-identical packages. The offline regression
passed with `node v22.24.0` on Linux: 61 shipped files, 10 locales, deterministic
Firefox/Brave archives, checksum verification and 10 tamper negative controls
(missing file, invalid manifest JSON, office locale key mismatch, `clipboardRead`,
`clipboardWrite`, `<all_urls>`, missing `default_locale`, extension locale key
mismatch, blank extension locale string and JavaScript syntax error).

Local loading:

1. **Firefox:** open `about:debugging#/runtime/this-firefox` → **Load Temporary Add-on…** and select `~/.cache/vibe/tmp/botplugin-dist/general-bots-botplugin-firefox.xpi`.
2. **Brave:** unzip `~/.cache/vibe/tmp/botplugin-dist/general-bots-botplugin-brave.zip` into a folder, open `brave://extensions/`, enable **Developer mode**, click **Load unpacked** and select that folder.
3. Reload the extension after changing `botplugin/` sources, then run the offline regression again.

Live Brave/Firefox UAT is still required for runtime clipboard shortcuts,
context-menu actions and MAIN-world suite context; the offline checks verify
packaging and static contracts only.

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
