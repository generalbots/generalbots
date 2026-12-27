# Paper 🟢 GA - AI Writing

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/paper-flow.svg" alt="Document flow" width="960" height="524"></div></figure>

> **Your intelligent document editor**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/paper-screen.svg" alt="Paper Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Paper is the AI-powered writing app in General Bots Suite. Create documents, reports, letters, and more with help from your AI assistant. Paper understands context, suggests improvements, and helps you write faster and better.
The Quicknote view formats its date labels with the browser when the shared suite date helper is not loaded, so a standalone view still initializes.

---

## Features

### Creating a New Document

**Method 1: Click New Document**

1. Click **+ New Doc** in the left sidebar
2. Start typing immediately
3. Save with **Ctrl/Cmd+S**; the status bar reports *Saving…* then *Saved*

**Method 2: From a template**

The sidebar's **Quick Start** grid posts to the template endpoints
(`botui/ui/suite/paper/partials/01_sidebar.html:65-110`):

| Button | Endpoint | Content |
|---|---|---|
| **Blank** | `POST /api/ui/paper/template/blank` | empty document |
| **Meeting** | `POST /api/ui/paper/template/meeting` | agenda and action items |
| **To-Do** | `POST /api/ui/paper/template/todo` | checklist |
| **Research** | `POST /api/ui/paper/template/research` | research notes |

Two more templates are registered on the server but have no sidebar button:
`report` and `letter` (`botpaper/src/lib.rs:54-59,83-88`).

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

The toolbar markup is `botui/ui/suite/paper/partials/02_toolbar.html`; the menu
is `partials/04_slash_menu.html`.

---

### AI Writing Assistant ✨

Paper's AI panel offers write, summarize, expand, improve and translate on the
current selection, plus a tone list (`paper-ai-*` keys in
`botlib/locales/en/ui-productivity.ftl:150-169`). The panel posts to
`/api/ui/paper/ai/{summarize,expand,improve,simplify}` and needs a configured
LLM; without one the request fails and the text is unchanged.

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

The sidebar lists the account's documents and has a search box that queries
`GET /api/ui/paper/search` as you type
(`botui/ui/suite/paper/partials/01_sidebar.html:33-40`). The editor has no
folder tree and no drag-and-drop: documents are flat and identified by title.

---

### Export

The **Export** button opens a modal with five formats
(`botui/ui/suite/paper/partials/07_export_modal.html`):

| Button | Handler | Current behaviour |
|---|---|---|
| Markdown | `GET /api/ui/paper/export/md` | writes `users/{owner}/exports/{title}.md` |
| HTML | `GET /api/ui/paper/export/html` | writes `users/{owner}/exports/{title}.html` |
| Plain Text | `GET /api/ui/paper/export/txt` | strips the markup and writes `.txt` |
| PDF | `GET /api/ui/paper/export/pdf` | placeholder: returns an alert string, writes nothing |
| Word (.docx) | `GET /api/ui/paper/export/docx` | placeholder: returns an alert string, writes nothing |

The handlers read the document id from `?id=`; the modal buttons do not send
it, and they use `hx-swap="none"`, so a click currently produces no file and no
visible feedback. The three writing handlers are `botpaper/src/export.rs:45-162`;
the two placeholders are `:13-43`. Exports land in the Drive `exports/` folder,
not in the browser's download folder. The modal offers no header, footer,
comment or page-number options.

---

### Version history

The Paper editor has no version-history panel. Its saves write straight to the
object store instead of going through the Files API, so the 20-revision history
described in [File versions](../../08-rest-api-tools/files-api.md#file-versions)
does not cover Paper documents. The Quick Note surface keeps a local history in
the browser (`quicknote-history.js`).

---

## Keyboard Shortcuts

Only four formatting shortcuts are wired in the editor's key handler
(`botui/ui/suite/paper/modules/01_paper_core.js:74-105`); everything else is a
toolbar button or a `/` command.

| Shortcut | Action |
|----------|--------|
| `Ctrl/Cmd+B` | Bold |
| `Ctrl/Cmd+I` | Italic |
| `Ctrl/Cmd+U` | Underline |
| `Ctrl/Cmd+S` | Save now |
| `/` | Open the command menu |
| `Tab` | Indent (browser default inside the editable area) |

The toolbar advertises `Ctrl+Z` for undo and `Ctrl+Y` for redo
(`partials/02_toolbar.html:12-24`); those are the browser's own editing
commands. There is no shortcut for headings, lists, links or AI actions — use
the toolbar or type `/`.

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

💡 **Search the sidebar** to find a document by title — there is no folder tree

### AI Tips

💡 **Be specific** when asking AI for help - better prompts = better results

💡 **Use "Make it shorter"** for concise professional writing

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
5. Paste your text back if needed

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
1. AI service temporarily unavailable
2. Network timeout
3. Request too long

**Solution:**
1. Wait a few seconds and try again
2. Try a shorter text selection
3. Refresh the page
4. Check if other AI features work

---

### Can't share a document

Paper has no share control and no per-document permission model. To give another
person a document, export it (Markdown, HTML or plain text) and share the file,
or share the Drive file that holds it
([Files API](../../08-rest-api-tools/files-api.md#sharing-with-people)).

---

### Export does nothing

**Cause:** the export buttons in the modal do not send the document id and use
`hx-swap="none"`, so the handler cannot find the document and its alert is never
inserted into the page.

**What to do:** read the exported copies the handlers can write
(`users/{owner}/exports/`) with a direct call that includes `?id=<document-id>`,
or copy the text out of the editor. PDF and Word export are placeholders.

---

## User Storage

Paper documents live in the bot's Drive bucket under the verified owner's
prefix: `users/{owner}/papers/current/` for the working copy and
`users/{owner}/papers/named/{title}/` for a named copy with `metadata.json`
(`botpaper/src/storage.rs:1-80`). `{owner}` is the verified user id resolved by
`PaperUser`, never an email, phone number or header supplied by the caller
(#2137). The same signed-in account therefore sees the same documents on every
device.

The bucket, the two bucket layouts and the per-user scope are documented once,
in [.gbdrive File Storage](../../02-architecture-packages/gbdrive.md#per-user-files-two-separate-scopes).
There is no `.gbusers` directory in any layout.

### Storage structure

```
{bot bucket}/
  users/{owner}/papers/
    current/
      {document-id}.md           # working copy (autosave)
    named/{title}/
      document.md                # named copy
      metadata.json              # id, title, timestamps, word count
  users/{owner}/exports/
    {title}.md | .html | .txt    # files written by Export
```

| Type | Location |
|---|---|
| Current | `users/{owner}/papers/current/{id}.md` |
| Named | `users/{owner}/papers/named/{title}/document.md` + `metadata.json` |
| Export | `users/{owner}/exports/{title}.{md,html,txt}` |

A title is lowercased, stripped of `/\:*?"<>|` and truncated to 50 characters
before it becomes a folder name (`storage.rs:46-70`).

### Saving

- **Ctrl/Cmd+S** posts to `POST /api/ui/paper/save` and reports *Saving…* then
  *Saved* in the status bar (`01_paper_core.js:286-310`).
- **Autosave** posts to `POST /api/ui/paper/autosave`, which always writes the
  non-named `current/` copy (`botpaper/src/handlers.rs:247-265`); the editor
  invokes it when it applies a document delta (`13_delta.js:68-105`). There is
  no fixed-interval timer.
- A failed save leaves the indicator as a retry control rather than silently
  dropping the change (`13_delta.js:104-109`).

### Getting documents back

Documents are listed from Drive by the app (`/api/ui/paper/list`), so they
survive a reload, a restart and a different device. The app's endpoints are
listed in [Paper API](../../08-rest-api-tools/paper-api.md).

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
