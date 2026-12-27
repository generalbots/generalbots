# Paper 🟢 GA - AI Writing

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/paper-flow.svg" alt="Document flow" width="960" height="524"></div></figure>

> **Your intelligent document editor**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/paper-screen.svg" alt="Paper Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Paper is the AI-powered writing app in General Bots Suite. Create documents, reports, letters, and more with help from your AI assistant. Paper understands context, suggests improvements, and helps you write faster and better. Documents are saved in the owner's Drive storage with metadata, searchable from the sidebar and backed by a 20-version history.

---

## Features

### Creating a New Document

**Method 1: Click New Document**

1. Click **+ New Doc** in the left sidebar
2. The new document is created in the owner's `current/` store and opened immediately
3. Start typing immediately
4. Save with **Ctrl/Cmd+S** or let the debounced autosave write the document; the status bar reports *Saving…* then *Saved*

**Method 2: From a template**

The sidebar's **Quick Start** grid calls the template endpoints
(`botui/ui/suite/paper/partials/01_sidebar.html:65-100`):

| Button | Endpoint | Content |
|---|---|---|
| **Blank** | `POST /api/ui/paper/template/blank` | empty document |
| **Meeting** | `POST /api/ui/paper/template/meeting` | agenda and action items |
| **To-Do** | `POST /api/ui/paper/template/todo` | checklist |
| **Research** | `POST /api/ui/paper/template/research` | research notes |

Two more templates are registered on the server but have no sidebar button:
`report` and `letter` (`botpaper/src/lib.rs`). Every template saves a real
document and opens it in the editor.

---

### Formatting Text

Use the toolbar, or type `/` in the editor to open the command menu:

| Control | What it does |
|---|---|
| Bold, italic, underline, strikethrough, highlight | inline formatting on the selection |
| Text colour | colour picker in the toolbar |
| Align left / centre / right | paragraph alignment |
| Bullet, numbered, to-do list | list styles |
| Link, image, table, code block, quote | insert a block |
| `/` menu | headings 1-3, lists, quote, code, divider, callout, table and image |

Formatting is saved as the editor's HTML for rich documents. Documents created
from templates or the sample seed are stored as Markdown and rendered to HTML
when opened; both formats can be exported and reopened. The toolbar markup is
`botui/ui/suite/paper/partials/02_toolbar.html`; the menu is
`partials/04_slash_menu.html`.

---

### AI Writing Assistant ✨

Paper's AI panel offers summarize, expand, improve, simplify, tone, translate
and a **Custom Prompt** command on the current selection. The panel posts JSON
to `/api/ui/paper/ai/{summarize,expand,improve,simplify,translate,tone,custom}`
with the selected text, tone or prompt, and reads the JSON result.

- The selected text is captured from the editor selection (or the hidden
  selection field) before the request.
- **Insert AI response** inserts the result at the caret; **Replace selection**
  replaces the selected text with the result. The change fires the editor
  input event, updates the word count and is saved by autosave or Ctrl/Cmd+S.
- Tone buttons send the chosen tone; Translate sends the language from the
  selector; **Run Command** requires both selected text and a non-empty custom
  prompt and sends `prompt` plus the selected text.
- Requests require a signed-in Paper user and a configured model. An empty
  selection, missing custom prompt or unavailable model is reported honestly in
  the response area with a localized message; no fake fallback text is inserted
  into the document.

**Generate Content:**

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>/write an introduction about renewable energy</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Here's a draft introduction:</p>
      <p>"Renewable energy has emerged as one of the most significant solutions to our global climate challenges. As fossil fuel reserves dwindle and environmental concerns grow, solar, wind, and hydroelectric power offer sustainable alternatives that can power our future while protecting our planet."</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

**Improve Writing Options:**

| Option | What It Does |
|--------|--------------|
| **📝 Improve writing** | General quality enhancement |
| **✂️ Make it shorter** | Condense without losing meaning |
| **📖 Make it longer** | Expand with more detail |
| **🎯 Make it clearer** | Simplify complex language |
| **💼 Make it professional** | Formal business tone |
| **😊 Make it friendly** | Casual, approachable tone |
| **🔧 Fix grammar** | Correct errors |
| **🌐 Translate** | Convert to another language |

**Summarize:**

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>/summarize this document</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📋 <strong>Document Summary:</strong></p>
      <p>This quarterly report covers company performance from January to March 2025. Key points:</p>
      <p>• Revenue grew 15% to $2.4M</p>
      <p>• 47 new customers acquired</p>
      <p>• 94% customer retention rate</p>
      <p>• Enterprise segment drove growth</p>
      <p>The report recommends expanding the sales team and investing in product development.</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

**Generate Ideas:**

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>/write 10 blog post ideas about productivity</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>💡 Here are 10 blog post ideas:</p>
      <p>1. "5 Morning Habits of Highly Productive People"</p>
      <p>2. "The Pomodoro Technique: A Complete Guide"</p>
      <p>3. "How to Eliminate Distractions While Working"</p>
      <p>4. "Time Blocking: Schedule Your Way to Success"</p>
      <p>5. "The 2-Minute Rule: Small Tasks, Big Impact"</p>
      <p>Would you like me to expand on any of these?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

---

### Document Organization

The sidebar lists the account's documents from Drive and has a search box that
queries `GET /api/ui/paper/search` as you type
(`botui/ui/suite/paper/partials/01_sidebar.html:33-40`). Search matches both
document titles and body text (case-insensitive). Documents are flat (no folder
tree or drag-and-drop); each row opens the document by its id and shows the real
title, storage type and last-edited time from the metadata sidecar. Named copies
use a folder badge and open by their document id as well.

**Save a copy** in the toolbar prompts for a name and writes a named copy under
`named/{title}/` with its own metadata; the copy opens in the editor and then
appears in the sidebar like any other document.

---

### Export

The **Export** button opens a modal with five real download formats
(`botui/ui/suite/paper/partials/07_export_modal.html`):

| Button | Handler | Behaviour |
|---|---|---|
| Markdown | `GET /api/ui/paper/export/md?id=…` | downloads a `.md` file; HTML editor content is converted to Markdown |
| HTML | `GET /api/ui/paper/export/html?id=…` | downloads a complete `.html` document |
| Plain Text | `GET /api/ui/paper/export/txt?id=…` | strips markup from Markdown or HTML and downloads `.txt` |
| PDF | `GET /api/ui/paper/export/pdf?id=…` | builds a real PDF and downloads it |
| Word (.docx) | `GET /api/ui/paper/export/docx?id=…` | builds a valid WordprocessingML `.docx` and downloads it |

The modal sends the current document id. Every handler also persists a copy in
the Drive `exports/` folder and returns the file as an attachment
(`botpaper/src/export.rs`, `export_files.rs`). Missing id, missing document and
build errors return JSON `error_key` + `error`; the modal shows a localized
status message instead of silently doing nothing. The modal offers no header,
footer, comment or page-number options.

---

### Version history

Every save and autosave snapshots the previous content when the title or body
changed, under `users/{owner}/papers/history/{document-id}/`. The newest 20
versions are retained; snapshots are JSON objects with title, content, save
time and word count. The toolbar **History** button opens the version modal:

1. The modal lists saved versions newest first with time, word count and a text
   preview; an empty list explains that saving creates the first version.
2. Selecting a version loads its full content in the preview pane.
3. **Restore this version** saves the selected version as the current document
   (snapshotting the current content first) and reloads the editor and sidebar.

History routes are `GET /api/ui/paper/history/{id}`,
`GET /api/ui/paper/version/{id}/{version}` and
`POST /api/ui/paper/restore/{id}/{version}`. History is owner-scoped like the
documents themselves. The Quick Note surface keeps its own local browser
history (`quicknote-history.js`).

---

## Keyboard Shortcuts

Only four formatting shortcuts are wired in the editor's key handler
(`botui/ui/suite/paper/modules/01_paper_core.js`); everything else is a toolbar
button or a `/` command.

| Shortcut | Action |
|----------|--------|
| `Ctrl/Cmd+B` | Bold |
| `Ctrl/Cmd+I` | Italic |
| `Ctrl/Cmd+U` | Underline |
| `Ctrl/Cmd+S` | Save now |
| `/` | Open the command menu |
| `Tab` | Indent (browser default inside the editable area) |

The toolbar advertises `Ctrl+Z` for undo and `Ctrl+Y` for redo
(`partials/02_toolbar.html`); those are the browser's own editing commands.
There is no shortcut for headings, lists, links or AI actions — use the toolbar
or type `/`.

---

## Tips & Tricks

### Writing Tips

💡 **Use headings** to organize your document - makes it scannable

💡 **Write first, edit later** - don't let perfectionism slow you down

💡 **Use AI to overcome writer's block** - ask for ideas or outlines

💡 **Break long paragraphs** into shorter ones for readability

### Productivity Tips

💡 **Use templates** for recurring documents (reports, meeting notes)

💡 **Learn keyboard shortcuts** - much faster than clicking

💡 **Use `/` commands** for quick AI assistance

💡 **Search the sidebar** by title or body to find a document

### AI Tips

💡 **Be specific** when asking AI for help - better prompts = better results

💡 **Select the text first** before Improve, Expand, Tone, Translate or a custom command

💡 **Use Insert or Replace** to apply a result, then save to keep it

💡 **Ask for multiple versions** and pick the best one

💡 **Use AI to check grammar** before sharing important documents

---

## Troubleshooting

### Document not saving

**Possible causes:**
1. Internet connection lost
2. Browser storage full
3. Session expired

**Solution:**
1. Check internet connection
2. Copy your text as backup (`Ctrl+A`, `Ctrl+C`)
3. Refresh the page
4. Log in again if prompted
5. Paste your text back if needed; a failed save keeps a local draft and marks the status as retryable

---

### Formatting not working

**Possible causes:**
1. Text not selected
2. Format not supported in current context
3. Browser compatibility issue

**Solution:**
1. Select the text first, then apply formatting
2. Try a different format
3. Use keyboard shortcuts instead of toolbar
4. Try a different browser

---

### AI features not responding

**Possible causes:**
1. No model is configured for the bot
2. No text is selected (or the custom prompt is empty)
3. Network timeout
4. Request too long

**Solution:**
1. Select text before using an AI action; enter a custom prompt for Run Command
2. Wait a few seconds and try again
3. Try a shorter text selection
4. Check the model configuration or ask an administrator to configure the LLM; the panel reports when AI is unavailable

---

### Can't share a document

Paper has no share control and no per-document permission model. To give another
person a document, export it (Markdown, HTML, plain text, PDF or Word) and share
the file, or share the Drive file that holds it
([Files API](../../08-rest-api-tools/files-api.md#sharing-with-people)).

---

### Export does nothing or fails

**Cause:** the document has not been saved yet (no document id), the document
was deleted, or the export request failed.

**What to do:** save the document first, check the modal status message (it is
localized for missing id, missing document and export failure), then retry.
PDF and Word files are generated locally without external calls; copies are
also written to `users/{owner}/exports/`.

---

## User Storage

Paper documents live in the bot's Drive bucket under the verified owner's
prefix: `users/{owner}/papers/current/` for the working copy,
`users/{owner}/papers/named/{title}/` for a named copy with `metadata.json`,
and `users/{owner}/papers/history/{id}/` for version snapshots
(`botpaper/src/storage.rs`, `history.rs`). `{owner}` is the verified user id
resolved by `PaperUser`, never an email, phone number or header supplied by the
caller (#2137). The same signed-in account therefore sees the same documents on
every device.

The bucket, the two bucket layouts and the per-user scope are documented once,
in [.gbdrive File Storage](../../02-architecture-packages/gbdrive.md#per-user-files-two-separate-scopes).
There is no `.gbusers` directory in any layout.

### Storage structure

```
{bot bucket}/
  users/{owner}/papers/
    current/
      {document-id}.md              # working copy (Markdown or editor HTML)
      {document-id}.metadata.json   # id, title, timestamps, word count, type
    named/{title}/
      document.md                   # named copy
      metadata.json                 # id, title, timestamps, word count, type
    history/{document-id}/
      {timestamp}-{hash}.json       # up to 20 version snapshots
  users/{owner}/exports/
    {title}.md | .html | .txt | .pdf | .docx
```

| Type | Location |
|---|---|
| Current | `users/{owner}/papers/current/{id}.md` + `.metadata.json` |
| Named | `users/{owner}/papers/named/{title}/document.md` + `metadata.json` |
| History | `users/{owner}/papers/history/{id}/{version}.json` |
| Export | `users/{owner}/exports/{title}.{md,html,txt,pdf,docx}` |

A title is lowercased, stripped of `/\:*?"<>|` and truncated to 50 characters
before it becomes a named folder (`doc_meta.rs`). Document ids are validated to
ASCII letters, digits, `-`, `_` and `.` so a caller cannot escape the owner
prefix.

### Saving

- **Ctrl/Cmd+S** posts to `POST /api/ui/paper/save` with JSON `{id,title,content}`
  and reports *Saving…* then *Saved* in the status bar (`01_paper_core.js`).
- **Autosave** posts the same JSON to `POST /api/ui/paper/autosave` after a
  short idle delay; the editor's document-delta hook also autosaves applied
  changes (`13_delta.js`). Both snapshot the previous version when content or
  title changes.
- A failed save leaves the indicator as a retry control and keeps a local draft
  rather than silently dropping the change.

### Getting documents back

Documents are listed from Drive by the app (`/api/ui/paper/list`), so they
survive a reload, a restart and a different device. The sidebar list opens the
newest document automatically when the editor is empty, and clicking any row
loads its id, title and saved content through the JSON response of
`GET /api/ui/paper/{id}`. The app's endpoints are listed in
[Paper API](../../08-rest-api-tools/paper-api.md).

### Sample fixture

`botpaper::seed::seed_paper_fixture` (wrapped for `PaperState` as
`seed_paper_fixture_for_state`) creates deterministic sample documents in the
given tenant/branch/owner scope: two `current/` documents with metadata, one
`named/` document with metadata and two versions of the welcome document. Ids
are hash-derived from `tenant:branch:key`, all user-facing titles and bodies
are localized (ten locales with English fallback), existing objects are skipped
so reruns are idempotent, and only the owner's `papers/` prefix is written. No
network calls, PII, secrets or paid model calls are involved.

---

## Automation

No Paper BASIC keyword is registered: searching the keyword registry for
`CREATE DOCUMENT`, `SAVE DOCUMENT`, `FIND DOCUMENT`, `SEARCH DOCUMENTS`,
`SUMMARIZE` or `READ USER DRIVE` returns nothing. A dialog that needs to
create or read a Paper document calls the app's own `/api/ui/paper/*` endpoints
([Paper API](../../08-rest-api-tools/paper-api.md)); there is no chat-native
primitive for it today.

---

## See Also

- [Drive App](./drive.md) - Store and organize files
- [Mail App](./mail.md) - Email your documents
- [Research App](./research.md) - Research topics for your writing
- [How To: Add Documents to Knowledge Base](../how-to/add-kb-documents.md)
