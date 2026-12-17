# General Bots Chrome Extension

<p align="center"><img src="../logo.svg" alt="General Bots" width="200"></p>

A professional-grade Chrome extension developed by [generalbots.org](https://generalbots.org) that enhances WhatsApp Web with server-side message processing capabilities and UI improvements.

## Features

- Message Interception: Captures messages before they're sent
- Server Processing: Sends message content to your server for processing
- Message Replacement: Updates the message with processed content before sending
- UI Enhancement: Option to hide the contact list for more chat space
- User-friendly Settings: Simple configuration through the extension popup
- Free AI Router: Routes GeneralBots SaaS chats through each person's own free AI providers
  (Kiro Free, NVIDIA NIM, LLM7.io, FreeAI, Free.ai, Pollinations, OpenRouter free models,
  Groq, Cerebras, Google Gemini and Mistral free tiers, plus any custom OpenAI-compatible API)

## Installation

### Developer Mode Installation

1. Clone or download this repository
2. Open Chrome and navigate to `chrome://extensions/`
3. Enable "Developer mode" in the top-right corner
4. Click "Load unpacked" and select the extension directory

### Chrome Web Store Installation

Publish the packed extension (`chrome://extensions` → "Pack extension") to the Chrome Web Store and link the listing here.

## Configuration

1. Click the General Bots icon in your Chrome toolbar
2. Enter your processing server URL
3. Toggle message processing on/off
4. Toggle contact list visibility

## Free AI Router

The extension can act as a per-user router for free AI providers on GeneralBots SaaS chats.
The server uses one generic `Free AI` provider; the extension holds the provider adapters and
credentials, and announces the available models to the server.

1. In General Bots web, open **Settings → AI accounts → Free AI** and click **Connect**.
   Copy the pairing code shown there.
2. In the extension, open **Advanced / Options → Connection → Free AI Router (botplugin)**,
   paste the pairing code and click **Pair extension**. The extension receives its session
   token automatically (the manual token field remains as a fallback).
3. Enable the providers you use and fill in their keys/credentials:
   - **Kiro**: paste the token JSON from Kiro CLI (`access_token`, `refresh_token`,
     optional `profile_arn`, or Builder ID `client_id`/`client_secret`; a raw social refresh token also works).
   - **NVIDIA NIM**: `nvapi-...` key from build.nvidia.com.
   - **LLM7.io**: optional token; keyless works for some routes.
   - **FreeAI (freeai.com)**: token; models such as `auto/coding:free`.
   - **Free.ai**: optional `sk-free-...` key (keyless works with `unused`).
   - **Pollinations**: no key needed for `openai-fast`.
   - **OpenRouter, Groq, Cerebras, Gemini, Mistral**: free-tier API keys.
   - **Custom**: any OpenAI-compatible base URL, key and model list.
4. Save. In the chat model picker choose **Free AI → Auto** (or a specific provider/model),
   and in **Settings → AI accounts → Free AI → models** switch on the models you want in the menu.
   The extension connects to `/ws/free-router` on the General Bots server and executes
   requests from this browser, so each person spends only their own free quota/keys.

Credentials stay in `chrome.storage.local` in the browser; the server stores only the linked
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
