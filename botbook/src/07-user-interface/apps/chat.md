# Chat 🟢 GA - AI Assistant

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/chat-flow.svg" alt="Chat message flow" width="960" height="632"></div></figure>

> **Your intelligent conversation partner**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/chat-screen.svg" alt="Chat Interface Screen" width="960" height="600"></div></figure>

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
  - [Ask about a message](#ask-about-a-message)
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

### Sample workspace

The branch common pack classifies Chat as a client fixture (`PackLayer::ClientFixture`):
it seeds no conversation rows for real tenants, because conversations belong
to the signed-in identity. The dedicated sample branch boot seed
(`botsampledata/src/db/seed_chat.rs`, #4734/#4375) adds two deterministic,
localized sample conversations for the sample user — one with the
`sample-chat-notes.txt` attachment reference — writes the synthetic attachment
and its server-authenticated owner marker to the sample bot's Drive inbox
(`sample.gborg/sample.gbai/sample.gbdrive/inbox/`), and sets the sample bot's
explicit `chat-fixture` configuration. Rows use branch-scoped UUIDv5 ids with
`ON CONFLICT` guards, so reruns are idempotent and no real tenant is touched.

The gated fixture provider (`botserver/src/llm/sample_chat_fixture.rs`) answers
only that explicitly configured sample bot (or a synthetic test bot with
`GB_CHAT_FIXTURE=1`). It streams deterministic, clearly labelled chunks,
acknowledges the seeded attachment, serves a sample tool follow-up, and never
opens a network connection or calls a paid model. Its shared JSON contract also
holds deterministic directives for the sample tool, classified error, provider
401 (`[fixture:401]`), explicit delayed reply (`[fixture:delay]`) and
retry-once (`[fixture:retry]`) flows. Localized fixture suggestion
chips (`chat-fixture-suggestion-notes`, `chat-fixture-suggestion-tool`) are
injected when neither Redis nor `start.bas` supplies suggestions; the second
chip carries an `invoke_tool` action for `sample_fixture_tool`, which the server
answers locally without a VM. The dedicated sample bot still receives its
`PROMPT.md` and skills in `.gbot/` (`botsampledata/src/drive.rs`), so a freshly
seeded sample tenant can start a conversation. History reads and writes remain
owner-scoped; the two-browser Chat UAT checklist is in `UAT.md`.

Delayed-reply fixture (#4375): `sample-chat.json` declares
`delayed_reply` (`conversation_key: status`, `switch_to_key: attachment`,
`delay_ms: 1500`) and the seed writes `chat-fixture-delay-ms=1500` on the
sample bot. The fixture provider waits that deterministic delay before the
first streamed chunk and emits chunks with a fixed 35 ms cadence, so live UAT
can send in one conversation, switch to the second while pending, observe the
reply only in the first, and reopen history without duplicates or paid model
calls. The offline guard is
`node scripts/tests/issue_4375_chat_delayed_reply_fixture_offline.js`.

---

## Features

### Real-Time Messaging

Chat sends and receives messages over a WebSocket. A link with a `q` parameter
can fill an empty composer. Review the draft and press **Send** to submit it.
Opening the link preserves existing drafts and leaves attachments unsent.
When you open Chat from Vibe, the selected project mention stays in the empty
composer while the conversation loads. An existing conversation draft takes priority.
A typed `@project` handoff resolves only inside the active bot's branch; a
failed branch lookup does not fall back to another branch. A Vibe project
request shows the normal consent card with the project, scope, operation and
intent; approval starts one run through Chat and reports the real run ID with
a Run Logger link.

Chat waits for the server to confirm the conversation before sending queued
messages. Signing out or losing the session clears pending sends. Restoring a
tab requires a matching workspace. Chat retrieves the conversation from the
server and checks access again. New tab snapshots omit message bodies.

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

Two composer affordances cover hands-on and hands-free use. **Add** opens one
chooser for local files, photos, the camera and Drive. **Voice** starts the
existing one-shot recorder and opens a labeled voice-settings sheet where
continuous voice and read-aloud live.

| Control | What it does |
|---------|--------------|
| 🎤 **Microphone** | Records one utterance and attaches it to the draft. It never sends automatically: the attachment waits for the person to press Send. BotModels `faster-whisper` transcribes it server-side (`/api/speech/totext`) when the turn is sent. Silence ends the recording automatically. |
| 🎧 **Continuous voice** | Opens a duplex session through botserver `/api/speech/duplex` to BotModels `/v1/audio/duplex`: microphone PCM streams continuously and the answer is spoken back. Speaking while the assistant talks triggers barge-in (playback stops and the server cancels the utterance). The panel labels the real transport: **Live voice — speak to interrupt** only after the socket is ready, otherwise **Turn-based voice (duplex unavailable)**. |
| 🔊 **Read aloud** | Toggles automatic reading of bot replies from the same voice-settings sheet. |

The composer keeps a visible recording strip (text, elapsed time and **Stop**)
while a one-shot recording or a live session is active. The elapsed timer is
decorative; a polite live region announces only start and stop, so assistive
technology is not interrupted every second
(`chat/modules/79b_voice_settings.js`, `partials/chat.html`). Microphone access
starts only after the person allows the consent card. Each live session asks
for separate permission because it streams audio and sends transcribed turns
automatically. Permission for a single recording covers only that mode. Device
consent expires with the login. The browser may also ask for permission.

Leaving the window stops a live session, releases
the microphone track and discards an unfinished one-shot recording instead of
sending it (`chat/modules/76_voice.js`).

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

The camera row in the Add chooser opens a live browser preview and captures
one frame as a JPEG attachment. The photo is staged on the draft, not sent:
the person reviews the chip and presses Send. The server describes image
attachments with BotModels (`/api/vision/describe`), so the assistant can
answer questions about the photo in the same turn. Browsers without
`getUserMedia` fall back to the native image-capture input
(`chat/modules/77_camera.js`).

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

When the sample fixture is active and both Redis and `start.bas` provide no
chips, the server sends the localized fixture suggestions instead
(`chat-fixture-suggestion-notes` and the `invoke_tool` chip
`chat-fixture-suggestion-tool`). The sample tool runs locally through
`sample_fixture_tool` and never starts a VM or calls a provider.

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

A chat upload is private to the person who staged it. The server writes a
server-authenticated owner marker beside the item under `inbox/.owners/`; the
preview and download routes read that marker and answer `404` when it is
missing, unreadable or belongs to somebody else, so a shared `inbox/` is not a
name-guessing oracle. Files uploaded before ownership tracking existed have no
marker and remain fail-closed: the chat says the file predates owner tracking
and asks for a re-upload instead of showing or downloading it. The same rule
applies to files older than the marker rollout on messaging channels. Channel
adapters write the marker for new media using the deterministic channel
identity of the conversation, so a channel upload is never left unowned by the
current code; a web caller has a different identity, so a channel-owned item
stays fail-closed outside that channel principal. There is no safe automatic
backfill for an older file: neither the Drive object nor the visible
`[image] inbox/...` message text carries a server-authenticated uploader, and
inferring one from message content would let a user claim a name they merely
saw. Re-uploading is the only recovery the UI offers.

**Attach from Drive** opens the Drive picker. Besides browsing, previewing and
attaching an existing file, the picker header carries an **Upload** control: the
chosen files are written to the folder the picker is showing through
`POST /api/files/write`, with the body the Drive app already sends (`path`,
base64 `content`, `scope: "bot"`, `botui/ui/suite/chat/chat-drive-upload.js`).
The write goes through the shared upload policy, and a file above the Drive
budget (75 MB of file behind the 100 MB request cap) is refused before any
request leaves the browser. When the upload finishes the picker re-lists the
folder, so the new file can be attached with one click, and the outcome is
announced in a `role="status"` region: an expired session, a folder without
write access, an over-limit file and a server failure each read differently.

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

Pre-built action chips for common requests. The default bot template declares
its chips with catalogue keys (`bot-suggest-check-weather`,
`bot-suggest-create-a-pdf-that-says-this-works`), so the starter chips follow
the person's language instead of shipping static English labels:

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

- The transcript loads when the window opens (`chat-session.js`, `loadSessionHistory`)
- Failed assistant error replies (classified provider errors and refusals) are
  persisted with the turn, so reopening the conversation shows the same
  localized error card the person saw live instead of dropping it
- Restored user messages rebuild their attachment chips from the history
  `attachments` field, so seeded or uploaded attachments remain visible after a
  reload
- Older turns arrive through the **show more…** control above the transcript, one
  500-turn page at a time (`loadMoreHistory`, `HISTORY_PAGE_TURNS`)
- The **Scroll to bottom** button returns to the latest message

### Ask about a message

Every message menu offers **Reply** and **Ask about this** (also reachable by
keyboard focus, long press and the context menu). Both attach a quoted chip
above the composer and leave the composer editable; the chip only seeds an empty
input, so an existing draft is preserved. **Jump back** returns to the quoted
message in the same conversation, and **Remove quote** removes the chip without
clearing what the person typed. Nothing is sent automatically
(`chat/chat-ask-about.js`, `chat/chat-ask-drafts.js`). Drafts and the visible
scroll anchor are stored per conversation, so switching threads and returning
restores both. Switching while the 200 ms save debounce is still pending saves
the departing text first and cancels that timer, so only a conversation the
person actually edited loses its draft. Text typed while the destination is
still loading is kept, and the composer keeps focus and announces the
conversation it now belongs to.

Cross-app handoffs arrive through the shared `js/entity-chat.js` draft. People's
**Message contact**, app assistant panels and record panels pass a scoped draft
to that handoff instead of typing into the composer themselves. A saved draft
is restored only into an empty composer, unrelated text is preserved, and a
selection that changes while Chat is loading never lands afterwards. The
reference is checked again before the draft is written. If Chat cannot open,
the reviewed question is kept and the notification offers **Retry**. Nothing is
sent automatically. A speaker-notes handoff from Slides keeps the notes as a
separate, removable composer block bound to the deck and slide that produced
them; notes from a different slide are never shown as the active one, and an
empty retrieval creates no draft.

### Inline suggestions across app surfaces

The title-bar Chat menu in any suite app offers a short suggestion chip, an
uncommitted continuation and a structured preview through one shared
controller (`js/inline-suggestions.js`). It asks at most one question per
focused surface: activating another app, retrying or closing cancels the
previous work. Input is capped at 240 characters, output at 180, and a single
per-user budget with error backoff stops runaway requests. Nothing starts on
launch, selection changes, hover or focus, and a hidden tab starts no request.
Choosing a phrase only fills the editable question; **Dismiss**, **Retry**,
**Turn off suggestions** and **Undo** are always next to the suggestions.
Turning suggestions off is one preference for every app, and a missing model
or provider falls back to the local catalog with Open Chat and manual entry
still available. Model text is treated as plain text, never markup or an
executable action.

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

The 16-payload XSS/mXSS corpus runs in CI through
`scripts/botcheck/src/bin/ui_tests_batch_100/gb7_sanitize_xss.rs` against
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
| `Enter` | Send the message (`botui/ui/suite/chat/chat-init_b.js`) |
| `Shift+Enter` | New line, without sending |
| `↑` (Up arrow) | Recall the last user message into an empty composer (`chat-edit-last.js`) |
| `PageUp` / `PageDown` | Scroll the transcript by one screen (`chat-init_b.js`) |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous conversation tab (`modules/21_tabs_events_boot.js`) |
| `Ctrl+W` | Close the active tab, unless it is pinned (`modules/21_tabs_events_boot.js`) |
| `Escape` | Cancel the active run when the focus is not in a field or a dialog; otherwise close the open menu or overlay (`modules/71_run_timeline.js`) |
| `←` `→` `Home` `End` | Move between conversation tabs while the tab strip has focus (`modules/20_tabs.js`) |
| `Enter` / `Space` | Activate the focused tab (`modules/20_tabs.js`) |
| `Delete` | Close the focused tab, unless it is pinned (`modules/20_tabs.js`) |

There is no command menu: `/` is an ordinary character in the composer.

---

## API Endpoints

The chat surface has one transport — a WebSocket — plus a small REST family for
turns, history, model tiers and attachments. Field-level contracts live in the
generated reference; this page names what is mounted and who may call it.

### WebSocket Connection

The browser opens `/ws` on the page host, using `wss` on HTTPS and `ws` on
HTTP. It authenticates with the session cookie. The query carries `session_id`,
`user_id` and `bot_name`. The server verifies conversation ownership and derives
the signed-in identity from the credential. The server's `connected` frame
identifies the verified login as `account_id` (null for guests) and the Chat
UUID as `user_id`. These can differ for numeric identity provider subjects.
The browser checks the login, conversation and bot before exposing the socket
to message senders or tools. Legacy native clients can still use
`access_token` or its alias `token` (`botserver/src/core/bot/ws/handler.rs`).

Chat and live voice check the browser's Origin before upgrading the connection.
The host and effective port must match unless the origin is explicitly allowed
or both endpoints use loopback. A wildcard does not authorize credentialed
cross-origin connections.

`message_type` is the ten-value enum of `botlib/src/message_types.rs`:

| Value | Constant | Meaning |
|---:|---|---|
| 0 | `EXTERNAL` | inbound message from an external system |
| 1 | `USER` | user turn — the default for an inbound frame |
| 2 | `BOT_RESPONSE` | bot answer, streamed in chunks |
| 3 | `CONTINUE` | keep processing |
| 4 | `SUGGESTION` | suggestion chip |
| 5 | `CONTEXT_CHANGE` | context switch |
| 6 | `TOOL_EXEC` | run the tool directly, without the LLM |
| 7 | `SYSTEM` | system notice |
| 8 | `SWITCHER_TOGGLE` | formatter switcher |
| 9 | `UI_ACTION` | UI action plan |

Voice is not a `message_type`: a recording travels as an ordinary attachment, and
the live path is the duplex socket described below.

[WebSocket Protocol](../ws-protocol.md) carries the full frame contract —
handshake parameters, the `BotResponse` fields, the
`run_cancel`/`run_resume`/`run_takeover` control frames and the delivery rules.

### REST Endpoints

**Session** requests use the browser's session cookie. The shared session
client includes the CSRF header on writes. Clients with a readable access
token can send it in the `Authorization: Bearer` header. Keep session tokens
out of browser URLs.

**Capability** requests use a separate, resource-specific token for embedded
images and frames. The server checks the capability before reading the file.

**Turns and conversation controls** (`#[cfg(feature = "chat")]`,
`botserver/src/main_module/routes/chat_handlers.rs`):

| Method | Path | Purpose | Auth |
|---|---|---|---|
| POST | `/api/chat` | JSON turn `{message \| content, context, session_id}` → `{reply, message, is_error, error, retryable, status, turn_status}` | Session |
| POST | `/api/chat/message` | HTMX form turn → one bot bubble; a failed turn carries `data-status="failed"` and `data-gb-retryable="1"` | Session |
| POST | `/api/sessions/current/message` | legacy alias of the HTMX turn, used by the launcher app chips | Session |
| POST | `/api/chat/context` | form `context_id` → `<span class="context-active">` | Session |
| POST | `/api/chat/sessions/new` | form `title` → a rendered conversation row with a fresh UUID; the row is not persisted | Session |
| GET | `/api/chat/models?bot=` | picker tiers, provider accounts and subscription agents; `404` for an unknown or foreign bot (#2796) | Session |

**History** (`botserver/src/main_module/routes/chat_history.rs`). The read,
rename, delete and truncate handlers answer `404` for a conversation owned by
another account; `unlock` answers `403` for the same case:

| Method | Path | Purpose | Auth |
|---|---|---|---|
| GET | `/api/chat/history/sessions?limit=&bot_name=&locked=1` | `{sessions: [{session_id, bot_id, title, created_at, updated_at, locked}]}`, newest first, conversations with at least one message; `locked=1` returns locked ids without titles | Session |
| GET | `/api/chat/history/sessions/:session_id/messages?limit=&offset=&include_activities=1` | Returns `{session_id, messages, has_more, offset, limit, activities}`. Locked conversations require the `X-GB-Conversation-Grant` header from the unlock step or return `423`. | Session |
| DELETE | `/api/chat/history/sessions/:session_id/messages` | clear the messages, keep the session → `{cleared, deleted_count}` | Session |
| PUT, PATCH | `/api/chat/history/sessions/:session_id` | rename `{title}` → `{renamed, title}` | Session |
| DELETE | `/api/chat/history/sessions/:session_id` | delete the conversation and its agent workspace folder → `{deleted}` | Session |
| POST | `/api/chat/history/sessions/:session_id/truncate` | `{from_index}` drops that visible turn and everything after it → `{truncated, deleted_count}` (regenerate and edit) | Session |
| POST | `/api/chat/history/sessions/:session_id/lock` | `{pin}`, 4–8 digits → `{locked}` | Session |
| POST | `/api/chat/history/sessions/:session_id/unlock` | `{pin}` → `{unlocked, unlock_token, expires_in}`; the conversation stays locked and the grant is short-lived | Session |

**Chat support surfaces.** Only the routes the chat shell calls are listed; each
is mounted behind the feature in the last column (`—` means always compiled):

| Method | Path | Purpose | Auth | Feature |
|---|---|---|---|---|
| GET | `/api/chat/attachments/preview?bot=&name=&download=1` | sanitized HTML preview of an attachment, or its original bytes with `download=1` | Capability | `chat` |
| POST | `/api/files/write` | save a generated artifact `{path, content (base64), scope}` | Session | `drive` |
| GET | `/api/speech/duplex?bot_id=` | Live voice streams binary PCM in both directions. If BotModels is unavailable, the upgrade returns `503` with `duplex_unavailable` and the client falls back to turn-based voice. | Session cookie | — |
| GET, PUT, DELETE | `/api/user/memory` | List, upsert or clear memory. Use `bot_id` for a bot-specific entry. To move an existing entry, include its `previous_scope` as `global` or the original bot UUID. | Session | — |
| DELETE | `/api/user/memory/:key?scope=global` | Delete one entry. Supply a bot UUID as `scope` for a bot-specific entry. Omitting the scope selects only the global entry. | Session | — |
| GET, PUT | `/api/user/memory-settings` | whether memory is enabled → `{enabled}` | Session | — |
| GET | `/api/consent/permissions`, `/api/consent/pending` | grants and pending permission cards for the caller | Session | `consent` |
| POST | `/api/consent/resolve` | answer a pending card | Session | `consent` |
| DELETE | `/api/consent/permissions/:id` | revoke one grant | Session | `consent` |
| GET | `/api/agent/vm/status`, `/api/agent/vm/resources` | agent workspace state for the caller | Session | `agent-vm` |
| GET | `/api/agent/vm/files?conversation_id=`, `/api/agent/vm/file?conversation_id=&path=` | list the conversation `output/` folder, fetch one file (base64) | Capability | `agent-vm` |
| POST | `/api/agent/vm/exec` | run code in the caller's workspace, scoped to the conversation folder | Session | `agent-vm` |

**Removed surfaces.** `/api/sessions/:id/history`, `/api/sessions/:id/end`,
`/api/voice/start`, `/api/voice/stop` and `/api/voice/status` are registered
nowhere in `botserver/`; history is the `/api/chat/history/*` family above, and
voice is the duplex socket plus the ordinary attachment path. `POST /api/sessions`
and `POST /api/sessions/:id/start` still mount, but both handlers are stubs that
return an empty body (`botserver/src/core/session/mod.rs`) — the WebSocket
handshake is what creates a conversation.

Full inventory of every mounted route: [REST API reference](../../08-rest-api-tools/README.md);
frame contract: [WebSocket Protocol](../ws-protocol.md).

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

| Affordance | Where |
|---|---|
| The transcript is a live log — `role="log"`, `aria-live="polite"`, `aria-relevant="additions"` — so a new answer is announced once | `botui/ui/suite/partials/chat.html` |
| Status regions (connection, voice, intake sheet, drive picker) are `role="status"` with `aria-live="polite"` | same file, `chat-drive-picker.js`, `modules/78_voice_mode.js` |
| The conversation strip is a real `tablist` with a roving `tabindex`; arrow keys move, `Enter`/`Space` activate and `Delete` closes | `modules/20_tabs.js` |
| The phone intake sheet is `role="dialog"` with `aria-modal="true"`; the backdrop and the Cancel row close it | `partials/chat.html` |
| Icon-only controls take their label from the locale catalog (`data-i18n-aria-label`) instead of a hardcoded string | `partials/chat.html` |
| Motion is suppressed under `prefers-reduced-motion: reduce` across the chat stylesheets | `botui/ui/suite/chat/*.css` |

Not implemented: there is no in-app font-size control (text follows the browser
zoom) and no `forced-colors` or `prefers-contrast` block exists in the chat
stylesheets.

---

## Troubleshooting

### Messages Not Sending

1. Read the connection line under the composer (`#connectionStatus`): it reports
   `connecting`, `connected` or the reason the socket stopped.
2. A bot that is private to another workspace refuses the dial before a socket
   exists; the panel asks for sign-in instead of retrying (`chat-websocket_b.js`,
   `showAuthRequired`).
3. A dropped socket reconnects with backoff; sending again while the strip says
   `connecting` only queues a retry. The reconnect warning is part of the Chat
   window: it never becomes a desktop-wide overlay, never covers another app's
   title-bar controls, and clears itself as soon as the socket is back.

### Voice Not Working

1. The browser asks for microphone permission on first use; a denial leaves a
   localized explanation in the panel instead of failing silently.
2. `getUserMedia` needs a secure context — HTTPS, or `localhost` in development.
3. Live duplex needs BotModels with the speech backends loaded. Without them the
   panel says **Turn-based voice (duplex unavailable)** and the record →
   transcribe → speak loop still works.

### Provider Errors

Classified provider failures (including HTTP 401/403 credentials, rate limits
and timeouts, even when wrapped as a retry failure) render the localized
`error-model-*` catalogue sentence in the UI language, and the failed assistant
reply stays in conversation history after a reload.

### History Not Loading

1. A conversation that never stored a message is not listed: the history endpoint
   filters empty sessions out (`chat_history/sessions.rs`).
2. Send the PIN in the JSON body of `POST /unlock`. Send the returned
   `unlock_token` in the `X-GB-Conversation-Grant` header when reading messages.
   A locked conversation returns `423` without a valid grant (`chat_history/messages.rs`).
3. A conversation owned by another account answers `404` by design; the handler
   never reveals that the session exists (`#2857`).

---

## On a phone

At widths up to 768 px the composer keeps a single **+** button. Tapping it
opens a bottom sheet with four 52 px rows — **Camera**, **Photos**, **File** and
**Drive**. Camera uses the device camera after the camera consent, Photos opens
an image-only picker, File attaches one or more documents, and Drive opens the
shipped Drive picker. Voice is a separate primary action: it starts dictation
and opens the labeled voice-settings sheet for continuous voice and read-aloud.
The legacy separate tool toggles stay visible on desktop
(`chat/modules/79_intake_sheet.js`, `chat/modules/79b_voice_settings.js`).

The composer follows the on-screen keyboard: its height is capped at 180 px and
further limited to 30 % of the visible viewport while that viewport is under
900 px (never below 64 px, `composerMax` in `chat-init_b.js`), so it shrinks as
the keyboard rises while the send button and the newest message remain in view.
Tables and long code blocks in replies scroll inside their own bubble; they never
create a page-level horizontal scrollbar. Optional modules load after first paint
— `defer` for the drive picker, code-block helpers, citations, consent cards,
memory, autotasks, computer-use, terminal, sandbox and engineer status, and
`botui/ui/suite/js/boot-budget.js` for the run-timeline modules — so the
transcript and composer are interactive before those modules finish.

## See Also

- [HTMX Architecture](../htmx-architecture.md) — How Chat uses HTMX
- [Suite Manual](../suite-manual.md) — Complete user guide
- [Tasks App](./tasks.md) — Create tasks from chat
- [Mail App](./mail.md) — Email integration
