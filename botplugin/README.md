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
