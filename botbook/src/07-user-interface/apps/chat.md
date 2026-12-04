# Chat 🟢 GA - AI Assistant

<img src="../../assets/suite/chat-flow.svg" alt="Chat message flow" style="max-width: 100%; height: auto;">

> **Your intelligent conversation partner**

<img src="../../assets/suite/chat-screen.svg" alt="Chat Interface Screen" style="max-width: 100%; height: auto;">

## Table of Contents

- [Overview](#overview)
- [Features](#features)
  - [Real-Time Messaging](#real-time-messaging)
  - [Voice Input](#voice-input)
  - [Camera](#camera)
  - [Conversation tabs](#conversation-tabs)
  - [Attachments](#attachments)
  - [App availability](#app-availability)
  - [Localization](#localization)
  - [Quick Suggestions](#quick-suggestions)
  - [Response Format Switchers](#response-format-switchers)
  - [Message History](#message-history)
  - [Markdown Support](#markdown-support)
  - [Web answers: dated sources and front pages](#web-answers-dated-sources-and-front-pages)
- [Keyboard Shortcuts](#keyboard-shortcuts)
- [API Endpoints](#api-endpoints)
  - [WebSocket Connection](#websocket-connection)
  - [REST Endpoints](#rest-endpoints)
- [Example Conversations](#example-conversations)
  - [Getting Information](#getting-information)
  - [Creating Tasks](#creating-tasks)
  - [Drafting Emails](#drafting-emails)
- [Accessibility](#accessibility)
- [Troubleshooting](#troubleshooting)
  - [Messages Not Sending](#messages-not-sending)
  - [Voice Not Working](#voice-not-working)
  - [History Not Loading](#history-not-loading)
- [On a phone](#on-a-phone)
- [See Also](#see-also)

## Overview

Chat is the conversation surface of the suite: the assistant answers over a WebSocket connection, keeps conversation history and exposes tool and suggestion buttons as the turn proceeds.

---

## Features

### Real-Time Messaging

Messages are sent and received instantly via WebSocket connection.

<div class="wa-chat">
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Hello! How can I help you today?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>What meetings do I have today?</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>You have 2 meetings scheduled:</p>
      <p>• 2:00 PM - Team Standup (30 min)</p>
      <p>• 4:00 PM - Project Review (1 hour)</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

### Voice Input

Two composer controls cover hands-on and hands-free use:

| Control | What it does |
|---------|--------------|
| 🎤 **Microphone** | Records one utterance, then sends it as an audio attachment. BotModels `faster-whisper` transcribes it server-side (`/api/speech/totext`) and the answer arrives as normal chat. Silence ends the recording automatically. |
| 🎧 **Continuous voice** | Opens a duplex session through botserver `/api/speech/duplex` to BotModels `/v1/audio/duplex`: microphone PCM streams continuously and the answer is spoken back. Speaking while the assistant talks triggers barge-in (playback stops and the server cancels the utterance). The panel labels the real transport: **Live voice — speak to interrupt** only after the socket is ready, otherwise **Turn-based voice (duplex unavailable)**. |

Microphone permission is requested by the browser on first use. If it is
denied, the composer shows a localized explanation instead of failing
silently. Recordings are ordinary chat attachments, so they also appear in the
conversation history and can be transcribed again later.

Live duplex needs BotModels with the speech backends loaded and the
`BOTMODELS_HOST`/API-key configuration used by attachment transcription. When
BotModels is absent, the socket cannot connect, or it closes abnormally, the
same button falls back to the record → transcribe → speak loop and says so in
the panel; it never presents the fallback as live. The duplex endpoint does not
perform acoustic echo cancellation, so the client gates microphone frames while
the assistant speaks and barge-in needs headphones or the browser's echo
cancellation.

### Camera

The camera button in the composer opens a live browser preview and captures
one frame as a JPEG attachment. The server describes image attachments with
BotModels (`/api/vision/describe`), so the assistant can answer questions about
the photo in the same turn. Browsers without `getUserMedia` fall back to the
native image-capture input.

The preview is declared ready from the frames themselves (`videoWidth > 0`,
polled plus `loadedmetadata`/`canplay`/`playing`/`requestVideoFrameCallback`),
never from `video.play()`: on the desktop WebView (WebKitGTK) that promise can
stay pending forever while the picture is already capturable, which used to
leave the dialog on "Waiting for the camera to start…" with a disabled shutter
(#2106). Readiness has its own 6 s deadline; if no frame arrives the dialog
closes and hands the user to the system picker with the reason, and after 2 s
the status names the device or says no video device was found. The Tauri shell
enables MediaStream/WebRTC and logs every allow/deny decision of the WebKitGTK
permission handler (`generalbots-webkit-permissions`), so the desktop log says
whether the WebView even asked for the camera.

### Conversation tabs

Each chat window can hold up to ten conversations. The tab strip is pinned
above the message canvas (CSS `order` keeps it there even when a restored
workspace re-attaches panes), the composer stays below the messages, and only
the message list scrolls — the window frame itself no longer grows a second
scrollbar.

One turn can carry several attachments: the file input is `multiple`, the
chip lists every name and total size, and the client sends a `files` array
(each with base64 content). The server stages each file under the bot's
`inbox/` and combines the extracted-text/media notes, so “summarize the PDF
and describe the image” works with both attached at once.

Suggestion chips are rendered from the session's Redis set. Redis is not
durable across a stack restart, so when the set is empty for a conversation
that already has history (start.bas is skipped), the server replays the
`ADD_SUGGESTION "…"` lines of the bot's start.bas. The chips therefore survive
reloads and restarts instead of disappearing until the next new conversation.

Code blocks carry a **Copy** button (the `chat-code-ux` module highlights and
wires it); the copied text is the raw code, not the rendered markup.

On phones (≤480 px) the composer keeps attach, web search, microphone and send;
camera and full-duplex move out of the row so the textarea is not squeezed to a
few dozen pixels. The model picker stays hidden at that width and is available
on larger windows.

The tab strip is a real `tablist`: each tab has `role="tab"`,
`aria-selected` and roving `tabindex`; Arrow keys/Home/End move, Enter or Space
activates, Delete closes a non-pinned tab. Ctrl+Tab and Ctrl+W continue to work.

Each tab owns one WebSocket and one session; reconnecting reuses the tab's
session id instead of minting a new conversation. A reload starts from the
canonical **Default** conversation (old parallel tabs reconnected stale
sockets), while tabs created in the current session stay in the strip. Hidden
tabs move into a `… +N` overflow menu rather than scrolling the strip.

Exactly one stock `<main id="messages">` may exist: a duplicate orphan main
used to split the window 50/50 and push the composer under the tabs. The chat
module now removes duplicates, restores the parked stock surface when Default
is focused, and replays its history once per session.

### Attachments

Generated files appear as attachment cards. Clicking the file name opens it in
a new browser tab: images, PDFs, text, audio and video use the raw file
endpoint, while Office documents use the sanitized server-side preview. The
explicit **Download** button keeps the save-to-disk behavior.

### App availability

The assistant is told only about applications the product profile actually
exposes. When a request needs an app that is not enabled (for example Weather
removed from `apps=`), the model answers in prose instead of emitting an
open-app plan. The client repeats the check before executing any plan, and
preview apps join the catalog only while the Preview switch is on.

### Localization

All desktop chrome (taskbar, Start, search, tray, clock tooltip, sidebar
sections) and chat controls are tagged with `data-i18n` keys served by
`GET /api/i18n/{locale}`. Missing keys fall back to the authored English text
instead of exposing the raw key. The language is chosen in
**Settings → Language & Region** and applies on the next load; dates and times
follow the same locale through `GBDateTime`.

### Quick Suggestions

Pre-built action chips for common requests:

| Chip | Action |
|------|--------|
| 📊 Tasks | Show your task list |
| 📧 Check mail | Display unread emails |
| 📅 Schedule | Today's calendar |
| ❓ Help | Available commands |

### Response Format Switchers

Persistent toggle buttons that control how AI formats responses. Unlike suggestions, switchers stay active until deactivated and can be combined.

**Available Format Options:**

| ID | Label | Description | Example Use Case |
|----|--------|-------------|------------------|
| tables | Tabelas | Responses as structured HTML tables | Comparisons, data summaries |
| infographic | Infográfico | Visual SVG and progress bar representations | Statistics, metrics, dashboards |
| cards | Cards | Card-based HTML layout with borders and shadows | Profiles, items, entities |
| list | Lista | Bulleted and numbered HTML lists | Steps, features, options |
| comparison | Comparação | Side-by-side HTML grid comparisons | Pros/cons, alternatives |
| timeline | Timeline | Chronological HTML timeline with border markers | History, events, milestones |
| markdown | Markdown | Standard CommonMark formatting | Documentation, code |
| chart | Gráfico | SVG charts (line, bar, pie, area) with axes and legends | Data visualization |

**Custom Switchers:**
You can also add custom format instructions:
```
ADD SWITCHER "sempre mostrar 10 perguntas" AS "Mostrar Perguntas"
```

**Using Switchers:**
1. Click any format chip to toggle it ON
2. Active switchers are highlighted with their color
3. Multiple switchers can be active simultaneously
4. Click again to toggle OFF
5. Format applies to all responses until deactivated

**Example Workflow:**

<div class="wa-chat">
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>[📊 Tabelas] [📈 Infográfico]</p>
      <p>Hello! How can I help you today?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Compare the three course options</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p><strong>Course Comparison Table:</strong></p>
      <table>
        <tr><th>Course</th><th>Duration</th><th>Price</th></tr>
        <tr><td>Basic</td><td>40h</td><td>$299</td></tr>
        <tr><td>Advanced</td><td>80h</td><td>$599</td></tr>
        <tr><td>Premium</td><td>120h</td><td>$999</td></tr>
      </table>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

**Technical Implementation:**
- Switchers are defined in start.bas using: `ADD SWITCHER "id" AS "Label"`
- Standard switchers use predefined IDs that map to backend prompts
- Custom switchers allow any instruction string: `ADD SWITCHER "custom prompt" AS "Label"`
- Frontend injects active switcher prompts into every user message
- Prompts are prepended with "---" separator
- Bot passes the enhanced message directly to LLM (no parsing needed)
- LLM follows the REGRAS DE FORMATO instructions to format output
- State is maintained during conversation session
- Each format has distinct color coding for easy identification
- Multiple switchers can be active simultaneously (all prompts concatenated)

### Message History

- Auto-loads previous messages on page open
- Scroll up to load older messages
- Click "Scroll to bottom" button to return to latest

### Markdown Support

Bot responses support full Markdown rendering:

- **Bold** and *italic* text
- `code snippets` and code blocks
- Bullet and numbered lists
- Links and images
- Tables

#### What is rendered and what is not (#2354)

Bot output is untrusted — a knowledge-base document, an inbound email, a web
search result or a prompt-injection can make the model emit markup. Every
bubble therefore passes the parsed markdown through one sanitizer
(`botui/ui/suite/chat/chat-sanitize.js`, `window.GBSanitize`) **before** it
reaches the page:

- the policy is an **allowlist** with a recorded version (`GBSanitize.VERSION`,
  mirrored and SHA-256-checked in `chat/sanitize-manifest.json`). Every tag and
  attribute must be on the list; unknown elements are unwrapped, and raw-text
  or foreign-content elements (including SVG) are removed with their subtree
- namespace confusion is rejected by checking `namespaceURI` as well as the
  local name: only XHTML and the MathML tags KaTeX needs survive
- every `on*` attribute (`onerror`, `onload`, …) is removed, as are `id` and
  `name` (DOM-clobbering gadgets)
- `javascript:`, `vbscript:`, `data:text/html`, `blob:` and `about:` URLs are
  dropped from URI attributes; inert raster image payloads
  (`data:image/png|jpeg|gif|webp|bmp`) are kept
- `parse → clean → serialize → re-parse` is repeated until the string is a
  fixed point of the parser; payloads that never converge fail closed to
  escaped text
- model-authored `<script>` elements are **never** executed — the chat no
  longer builds functions from reply text

The 16-payload XSS/mXSS corpus runs in CI (`webtest-sanitize-xss.js`) against
the same policy; `GBSanitize.selfTest()` runs it in a real DOM.

The same rule applies while a reply is still streaming. Interactive code the
model writes belongs in the artifact preview, which runs in a sandboxed iframe
without `allow-same-origin`; the chat document itself never runs it.

### Web answers: dated sources and front pages

When the composer's **Web** switch is on, the turn is searched and the hits are
injected as the freshest system block. Before the prompt is built the hits are
cleaned up (`botserver/src/core/bot/pipeline/web_sources.rs`): dead URLs
(404/410), section/tag hubs (`/tudo-sobre/`, `/tag/`, `/politica/<topic>/`) and
duplicate stories are removed, and every surviving article is probed once for
its publish date (`article:published_time`, JSON-LD, `<time>`, `.../YYYY/MM/DD/`
URLs). The answer contract is one line per item — the headline in bold,
linked to the article URL, then `— outlet, YYYY-MM-DD` (the date alone, so the
line reads the same in any language) — and the same
sources arrive as citation chips above the answer, each showing the outlet and
the date.

A turn that asks for newspaper **front pages** as pictures is answered with
rendered images instead (`botserver/src/core/bot/pipeline/front_page.rs`): the
publication's home page is captured in the browser, checked to be a real page
capture (PNG signature, plausible dimensions) rather than a placeholder, stored
in the bot's Drive under `conversations/front-pages/`, and shared by token so
the chat can display it. The model receives the exact markdown image plus the
Drive link and never has to guess a URL. A capture that fails is reported as
such, with the publication's front-page link, so no newspaper is dropped
silently; an image that later fails to load degrades to its caption and a link.


---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Enter` | Send message |
| `Shift+Enter` | New line (without sending) |
| `↑` (Up arrow) | Edit last message |
| `/` | Open command menu |
| `Escape` | Cancel current action |

---

## API Endpoints

### WebSocket Connection

```
ws://your-server:9000/ws
```

**Message Types:**
- `TEXT (1)` - Regular text messages
- `VOICE (2)` - Voice messages
- `CONTINUE (3)` - Continue interrupted responses
- `CONTEXT (4)` - Context changes
- `SYSTEM (5)` - System messages

### REST Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/sessions` | GET | List sessions |
| `/api/sessions/current/message` | POST | Send message (current session) |
| `/api/sessions/current/history` | GET | Get chat history (current session) |
| `/api/sessions/:id` | GET | Get session details |
| `/api/sessions/:id/history` | GET | Get chat history by ID |
| `/api/sessions/:id/start` | POST | Start session |
| `/api/sessions/:id/end` | POST | End session |
| `/api/voice/start` | POST | Start voice recording |
| `/api/voice/stop` | POST | Stop voice recording |
| `/api/voice/status` | GET | Get voice status |

> **Note:** The frontend uses `/api/sessions/current/*` endpoints which resolve to the active session automatically.

---

## Example Conversations

### Getting Information

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>What's the weather like today?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Currently in your area:</p>
      <p>🌤 Partly cloudy, 72°F (22°C)</p>
      <p>Wind: 8 mph from the west</p>
      <p>Humidity: 45%</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

### Creating Tasks

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Remind me to call John tomorrow at 3pm</p>
      <div class="wa-time">14:20</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Task created:</p>
      <p>📋 Call John</p>
      <p>📅 Tomorrow at 3:00 PM</p>
      <p>Would you like me to set a notification?</p>
      <div class="wa-time">14:20</div>
    </div>
  </div>
</div>

### Drafting Emails

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Write an email declining the meeting tomorrow</p>
      <div class="wa-time">09:15</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Here's a draft:</p>
      <p><strong>Subject:</strong> Unable to Attend Tomorrow's Meeting</p>
      <p>Hi [Name],</p>
      <p>Thank you for the invitation. Unfortunately, I have a scheduling conflict and won't be able to attend tomorrow's meeting.</p>
      <p>Would it be possible to reschedule, or could someone share the meeting notes with me afterward?</p>
      <p>Best regards, [Your name]</p>
      <p>[📧 Send] [✏️ Edit] [🗑 Discard]</p>
      <div class="wa-time">09:15</div>
    </div>
  </div>
</div>

---

## Accessibility

- Full keyboard navigation
- Screen reader announcements for new messages
- High contrast mode support
- Adjustable font sizes
- ARIA labels on all interactive elements

---

## Troubleshooting

### Messages Not Sending

1. Check connection status indicator
2. Verify WebSocket is connected
3. Try refreshing the page
4. Check browser console for errors

### Voice Not Working

1. Allow microphone permissions in browser
2. Check device microphone settings
3. Try a different browser
4. Ensure HTTPS connection (required for voice)

### History Not Loading

1. Check network connection
2. Verify API endpoint is accessible
3. Clear browser cache
4. Check for JavaScript errors

---

## On a phone

At widths up to 768 px the composer keeps a single **+** button. Tapping it
opens a bottom sheet with four 52 px rows — **Camera**, **Photos**, **File** and
**Voice**. Camera uses the device camera (`capture="environment"`), Photos
opens an image-only picker, File attaches one or more documents, and Voice asks
for microphone permission once through a consent card before recording. The
legacy separate tool toggles stay visible on desktop.

The composer follows the on-screen keyboard: its height is capped at
`min(180px, 30% of the visible viewport)`, so it shrinks as the keyboard rises
while the send button and the newest message remain in view. Tables and long
code blocks in replies scroll inside their own bubble; they never create a
page-level horizontal scrollbar. Optional modules (voice, camera, citations,
sandbox, run timeline and similar) load with `defer`, so the transcript and
composer are interactive before those modules finish.

## See Also

- [HTMX Architecture](../htmx-architecture.md) — How Chat uses HTMX
- [Suite Manual](../suite-manual.md) — Complete user guide
- [Tasks App](./tasks.md) — Create tasks from chat
- [Mail App](./mail.md) — Email integration
