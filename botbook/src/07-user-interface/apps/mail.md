# Mail 🟢 GA - Email Client

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/mail-flow.svg" alt="Mail delivery flow" width="960" height="524"></div></figure>

> **Your intelligent inbox**

> **Supported.** Mail is in the supported catalogue and covered by the product matrix. Advanced behaviour still changes between releases, so rehearse a new rule or signature before relying on it in production.

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/mail-screen.svg" alt="Mail Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Mail is the email application in General Bots Suite. Read, compose, and organize your emails with AI assistance. Mail helps you write better emails, find important messages, and stay on top of your inbox without the clutter.

---

## Features

### Folders

| Folder | Description |
|--------|-------------|
| 📥 Inbox | Incoming messages |
| ⭐ Starred | Important emails |
| 📤 Sent | Sent messages |
| 📝 Drafts | Unsent drafts |
| 🗑️ Trash | Deleted emails |

### Labels

| Label | Icon | Use For |
|-------|------|---------|
| Urgent | 🔴 | Time-sensitive |
| Personal | 🟢 | Private emails |
| Work | 🔵 | Professional |
| Finance | 🟡 | Bills & money |
| Custom | 🟣 | Create your own |

### Email Actions

| Action | Description |
|--------|-------------|
| **Reply** | Respond to sender |
| **Reply All** | Respond to all recipients |
| **Forward** | Send to someone else |
| **Archive** | Remove from inbox |
| **Star** | Mark as important |
| **Label** | Organize with labels |
| **Delete** | Move to trash |

### Addressing, recipient chips and drafts

Typing in **To** or **Cc** opens one suggestion list built from recent
correspondents of the caller's mailboxes, permitted XRM contacts and directory
entries; each row names its source. Arrow keys move, Enter picks and Escape
closes. **Bcc** never searches, so a blind copy is not exposed through the
picker.

A picked or typed address becomes an editable chip: it can be removed with
`Backspace`, moved between To/Cc/Bcc, or pasted as a list. An address that is not
valid stays visible with its own warning, and Send refuses it. The composer keeps
a local snapshot per account on every change, so minimizing, closing or losing
the network keeps the text. The address still being typed is part of that
snapshot: leaving the field, rotating the phone or sending the app to the
background writes the exact text before the page can unload, and an input method
composition is kept as text instead of being committed as a chip. A restored
token appears once — as the chip a blur committed or as the text still in the
field, never both. **Save Draft** writes the same row
(`POST /api/email/draft/auto` with `draft_id`) instead of creating a copy; the
**Drafts** view reopens it from `GET /api/email/draft/:id`. A row deleted
elsewhere is
saved as a copy, and Discard or a successful Send deletes it. Attachment names
travel with the draft; only a file that fits the snapshot budget is restored
from the device, and the status line asks for the others to be attached again.

### Formatting toolbar

Bold, Italic and Underline carry the same names, tooltips and `Ctrl+B` / `Ctrl+I`
/ `Ctrl+U` shortcuts as the Docs, Slides and Sheet toolbars; Attach, Insert link,
Insert image, Insert signature and Insert template stay Mail-specific. Each
icon-only button has an accessible name, and its tooltip shows the shortcut.
Switching language relabels the composer toolbar, including one that was mounted
after the page loaded, and a long translation wraps instead of clipping the icon.

### Reviewable tone edits

The composer offers neutral, warm, concise, formal and firm rewrites. The
rewrite is shown before/after with **Apply**, **Discard** and **Undo**; the draft
is not changed until Apply. Quoted replies, signatures, links, addresses and
factual values are masked before the text reaches a model and restored after, so
they cannot be rewritten. A draft that changes while the comparison is prepared
keeps the newer text and offers a fresh comparison. The control is hidden when
the organisation switches it off (`email-tone-edits=false`) and the request is
refused; a draft that looks sensitive requires an explicit confirmation before
it is sent to a provider. Without a provider the deterministic fallback still
produces a reviewable suggestion, and nothing is ever sent automatically.
`POST /api/email/refine-draft` answers the comparison and
`GET /api/email/compose/capabilities` says whether the control is available.

### Conversation context

Opening a conversation loads `GET /api/ui/email/thread/:thread_id/context`. The
panel offers **Ask about thread**, **Summarize**, **Find commitments** and
**Draft reply** from an editable intent and reference, over the messages the
reader ticks; Bcc, tracking metadata, hidden recipients and unselected
attachments are excluded. It also lists related contact, account, opportunity
and ticket records: search is scoped to the caller's workspace, link/unlink are
recorded in `mail_thread_record_links` and every linked record opens in a new
tab with a `return` path back to the conversation. **Create from this
conversation** prepares a Task, Calendar invitation, Meet follow-up or Drive copy
with its destination, permissions, times and selected attachments
(`POST /api/email/thread/:thread_id/follow-up`); the card states *prepared — not
created yet*, and a retry resolves to the same prepared action.

### Read tracking (optional)

Read tracking is off by default. An administrator enables it with
`email-read-pixel=true` and a clean HTTPS origin in `email-tracking-origin`;
`email-tracking-mode=opt-in` then allows the sender to tick **Track possible
opens** for one message and acknowledge the estimate. Without all three, or for
a plain-text, signed or encrypted message, no pixel is added. The URL carries
only an opaque token. `GET /api/email/tracking/status/:id`, `/list`, `/stats`
and `/preview` are authenticated and scoped to the sender's mailboxes;
`POST /api/email/tracking/revoke/:id` and
`DELETE /api/email/tracking/record/:id` revoke or delete the record. Sent and the
Tracking view show *possible opens*, last activity and an uncertainty chip;
machine, proxy and unattributed requests are shown separately and zero loads are
never labelled unread. Bcc is not stored for a tracked send. A per-message
**Notify me** choice (off by default) writes at most one in-app *Possible open*
notification per message, honouring mute and quiet hours
(`/api/email/tracking/notifications`).

### Campaign email snapshots

Email campaigns archive one self-contained RFC 5322/MIME `.eml` snapshot per
recipient attempt, correlated with the campaign, run, recipient, provider
message ID and delivery status. The archived HTML keeps archived external
assets as `cid:` inline parts and records every external URL, with its fetch
status and hash, in the asset manifest. Campaign Studio opens the historical
preview and downloads the `.eml`; campaign deletion follows the configured
retention and legal-hold rules. See
[Campaigns](./campaigns.md#eml-archive) for the storage fields, routes and
asset limits.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `C` | Compose new email |
| `R` | Reply |
| `A` | Reply all |
| `F` | Forward |
| `E` | Archive |
| `S` | Star/unstar |
| `Delete` | Move to trash |
| `Ctrl+Enter` | Send email |
| `Escape` | Close/cancel |
| `↑` / `↓` | Navigate emails |

---

## Email via Chat

### Checking Your Inbox

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Check my email</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📥 You have 5 unread emails:</p>
      <p>⭐ Sarah Johnson - Q2 Report Review</p>
      <p>📧 Mike Chen - Meeting Tomorrow</p>
      <p>📧 LinkedIn - 5 new connections</p>
      <p>📧 Newsletter - Weekly Tech Digest</p>
      <p>📧 HR Team - Policy Update</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Reading an Email

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Read the email from Sarah</p>
      <div class="wa-time">09:01</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📧 <strong>Q2 Report Review</strong></p>
      <p>From: Sarah Johnson</p>
      <p>Date: Today at 10:32 AM</p>
      <p>---</p>
      <p>Hi,</p>
      <p>Please review the attached Q2 report and let me know if you have any questions. I've highlighted the key metrics on page 3.</p>
      <p>📎 Q2-Report.pdf (2.4 MB)</p>
      <p>---</p>
      <p>[Reply] [Forward] [Archive]</p>
      <div class="wa-time">09:01</div>
    </div>
  </div>
</div>

### Composing an Email

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Write an email to John about the project deadline</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📝 Here's a draft:</p>
      <p><strong>To:</strong> john@company.com</p>
      <p><strong>Subject:</strong> Project Deadline Update</p>
      <p>---</p>
      <p>Hi John,</p>
      <p>I wanted to touch base regarding the project deadline. Could we schedule a quick call to discuss the timeline and any potential adjustments needed?</p>
      <p>Let me know your availability.</p>
      <p>Best regards</p>
      <p>---</p>
      <p>[📤 Send] [✏️ Edit] [🗑️ Discard]</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Send it</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Email sent to John!</p>
      <p>📤 Subject: Project Deadline Update</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

### AI-Assisted Writing

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Write a polite email declining the meeting invitation for tomorrow</p>
      <div class="wa-time">14:20</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📝 Here's a polite decline:</p>
      <p><strong>Subject:</strong> Re: Meeting Tomorrow</p>
      <p>---</p>
      <p>Hi Mike,</p>
      <p>Thank you for the invitation. Unfortunately, I have a scheduling conflict and won't be able to attend tomorrow's meeting.</p>
      <p>Would it be possible to reschedule, or could someone share the meeting notes with me afterward?</p>
      <p>Thanks for understanding.</p>
      <p>Best regards</p>
      <p>---</p>
      <p>[📤 Send] [✏️ Edit] [🗑️ Discard]</p>
      <div class="wa-time">14:20</div>
    </div>
  </div>
</div>

### Searching Emails

In the Mail app, open **Filters** beside the search box and combine free text,
sender, folder, attachment, date and unread. Each active filter becomes a chip
that can be removed on its own, and the same chips return when the window is
reopened. A search loads the first 50 messages and **Load more** appends the next
page; the count says how many are loaded, never a guessed total.

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Find emails about the budget from last month</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🔍 Found 3 emails about "budget" from last month:</p>
      <p>📧 Finance Team - Q1 Budget Review (Apr 15)</p>
      <p>📧 Sarah - Budget Approval Needed (Apr 10)</p>
      <p>📧 John - Budget Questions (Apr 5)</p>
      <p>Which one would you like to read?</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
</div>

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/ui/email/fixture` | POST | Seed the release-safe localized demo mailbox for the verified caller |
| `/api/ui/email/list` | GET | List messages for the rendered inbox view |
| `/api/email/list` | POST | List messages from a connected mailbox |
| `/api/ui/email/content/:id` | GET | Read one message |
| `/api/ui/email/:id/delete` | DELETE | Permanently delete one owned message |
| `/api/email/send` | POST | Send email (local Sent-only path for the demo mailbox) |
| `/api/email/draft` | POST | Save draft |
| `/api/email/draft/auto` | POST | Upsert the open draft |
| `/api/email/draft/:id` | GET / DELETE | Reopen or discard a saved draft |
| `/api/email/rules` | POST | Create an auto-filing rule |
| `/api/email/rules/:id` | DELETE | Delete one owned rule |
| `/api/email/rules/:id/enabled` | POST | Enable or disable one owned rule |
| `/api/email/labels` | POST | Create a category |
| `/api/email/labels/delete` | POST | Delete a category without deleting messages |
| `/api/email/folders/delete` | POST | Remove a local folder and move its mail to Trash |
| `/api/email/signatures` | GET / POST | List or create signatures |
| `/api/email/signatures/:id` | GET / PUT / DELETE | Read, edit or delete a signature |
| `/api/ui/email/signatures` | GET | Rendered signature list |
| `/api/email/search` | GET | Search emails (filtered) |
| `/api/ui/email/search` | GET | Plain authenticated search fragment |
| `/api/email/refine-draft` | POST | Reviewable tone comparison |
| `/api/email/compose/capabilities` | GET | Tone/tracking availability for the composer |
| `/api/ui/email/thread/:thread_id/context` | GET | Related-record and assistant panel |
| `/api/email/thread/:thread_id/assist` | POST | Ask, summarize, commitments or draft reply |
| `/api/email/thread/:thread_id/follow-up` | POST | Prepare a Task/Calendar/Meet/Drive action |
| `/api/email/tracking/preview` | GET | Administrator origin/feature check |
| `/api/email/tracking/status/:tracking_id` | GET | Estimated opens for one sent message |
| `/api/email/tracking/revoke/:tracking_id` | POST | Revoke a tracking token |
| `/api/email/tracking/record/:tracking_id` | DELETE | Delete tracking data |

### Query Parameters

| Parameter | Values | Default |
|-----------|--------|---------|
| `folder` | `inbox`, `sent`, `drafts`, `trash`, `starred` | `inbox` |
| `label` | Label name | none |
| `unread` | `true`, `false` | none |
| `limit` | 1-100 | 25 |
| `offset` | Number | 0 |

### Send Email Request

```json
{
    "to": ["john@company.com"],
    "cc": [],
    "bcc": [],
    "subject": "Project Update",
    "body": "Hi John,\n\nHere's the latest update...",
    "attachments": ["file-id-123"]
}
```

### Email Response

```json
{
    "id": "msg-456",
    "from": "sarah@company.com",
    "to": ["you@company.com"],
    "subject": "Q2 Report Review",
    "body": "Hi,\n\nPlease review the attached...",
    "date": "2025-05-15T10:32:00Z",
    "read": false,
    "starred": true,
    "labels": ["work"],
    "attachments": [
        {
            "id": "att-789",
            "name": "Q2-Report.pdf",
            "size": 2457600
        }
    ]
}
```

---

## Connecting a Mailbox

The Mail application supports two ways of authenticating a mailbox, and the
account form offers both.

### Password (IMAP/SMTP)

Fill in the mailbox address, the password and the IMAP/SMTP hosts. The accounts
is verified against the server before it is stored, so a host that cannot be
reached is rejected with the reason instead of appearing as an empty inbox. A
mailbox that requires an app password (Gmail with two-factor authentication, for
example) is added the same way, using the app password.

### Provider sign-in (Microsoft 365, Outlook.com, Gmail)

Microsoft no longer accepts a password over IMAP/SMTP, so those mailboxes are
connected through the provider's own consent screen:

1. Enter the mailbox address in the account form.
2. Choose **Connect Microsoft 365** or **Connect Google**.
3. Approve the requested mail scopes on the provider's page.

The refresh token is stored with the account, so the connection is renewed in
the background and the mailbox keeps syncing without a new sign-in.

An administrator configures the client credentials and the signing secret:

```
MAIL_OAUTH_MICROSOFT_CLIENT_ID / MAIL_OAUTH_MICROSOFT_CLIENT_SECRET
MAIL_OAUTH_GOOGLE_CLIENT_ID / MAIL_OAUTH_GOOGLE_CLIENT_SECRET
MAIL_OAUTH_STATE_SECRET
MAIL_OAUTH_REDIRECT_BASE   # optional, defaults to the request host
```

### Sync Health

Every account shows a **Sync error** badge while the last background pass failed.
Hover the badge for the reason. Without it an unreachable mailbox was
indistinguishable from an empty one.

### Sample mailbox fixture

The release-safe authenticated `POST /api/ui/email/fixture` seeds the local
`demo@generalbots.local` mailbox for the verified caller's own owner and branch
(a `locale` query or browser language selects localized copy). Its deterministic
UUIDv5 rows cover four inbox messages and eight total messages across Inbox,
Sent, Archive, Work and Finance (unread, flagged and attachment messages
included), Work/Finance/Personal categories with assignments, a saved draft, an
archive-newsletters rule and a default signature. Rerunning updates the same
rows instead of duplicating them; an unauthenticated caller receives 401 and no
SMTP, IMAP, network or paid model call is made
(`botserver/crates/botemail/src/fixture.rs`, `fixture_seed.rs`,
`fixture_objects.rs`). The debug-only sample boot seed in
`botserver/crates/botsampledata/src/email*.rs` remains scoped to the dedicated
sample tenant.

Messages composed from the demo mailbox are accepted into Sent locally without
opening an SMTP connection; the confirmation states that no external message
was sent. Local fixture attachments travel with the message and use the same
authenticated download route as synced attachments
(`botserver/crates/botemail/src/attachment_local.rs`). A custom folder in the
rail lists the messages filed in it, and the plain search fragment
`/api/ui/email/search` uses the same authenticated, mailbox-scoped search as the
filtered search view.

### Cleanup and deletion

- Remove a saved rule with `DELETE /api/email/rules/:id`; only the signed-in
  owner's rule is deleted (a foreign or unknown id answers 404) and the rule
  list refreshes immediately after the confirmation.
- Permanently remove one owned message with `DELETE /api/ui/email/:id/delete`.
  The UI route is allowed for signed-in members by the same RBAC catalogue that
  serves `GET`/`POST` under `/api/ui/email/**`.
- Drafts, categories, local folders and signatures keep their own delete
  endpoints (`DELETE /api/email/draft/:id`, `POST /api/email/labels/delete`,
  `POST /api/email/folders/delete`, `DELETE /api/email/signatures/:id`).

---

## Configuration

Configure email defaults in `config.csv`:

```csv
key,value
smtp-server,smtp.gmail.com
smtp-port,587
imap-server,imap.gmail.com
imap-port,993
email-from,Your Name <you@gmail.com>
```

---

## Troubleshooting

### Emails Not Loading

1. Check internet connection
2. Verify email credentials
3. Check IMAP settings
4. Look for the **Sync error** badge on the account and read its reason
5. Refresh the page

### Send Fails

1. Check recipient address
2. Verify SMTP settings
3. Check attachment size (max 25MB)
4. Try again in a moment

### Missing Emails

1. Check spam/junk folder
2. Verify filters aren't hiding emails
3. Check trash folder
4. Sync may take a few minutes

---

## Integration Features

### Snooze
Hide an email until later. Click the snooze button in the toolbar to pick a time (later today, tomorrow, next week). The email reappears automatically at the chosen time via `POST /api/email/snooze`.

### CRM Panel
When viewing an email, the CRM panel automatically looks up the sender via `GET /api/xrm/contact/by-email/:email` and shows linked deals. Click **Log to CRM** to record the email against a contact or opportunity.

### AI Lead Suggestion
If the email looks like a sales inquiry, an AI banner appears offering to create a lead via `POST /api/ai/extract-lead`.

### Campaign Actions
Add the sender to a marketing list directly from the email via `POST /api/xrm/lists/:id/members`.

### Smart Replies
AI-suggested short replies appear below the email content.

## Enabling Mail

Add `mail` to `apps=` in `botserver/.product`:

```
apps=...,mail
```

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Chat App](./chat.md) - Send quick emails via chat
- [Email API](../../08-rest-api-tools/email-api.md) - API reference
- [SEND MAIL Keyword](../../04-basic-scripting/keyword-send-mail.md) - BASIC integration
- [Intelligent Email Triaging](../../03-knowledge-ai/intelligent-email-triaging.md) - LLM-powered email classification & calendar conflict resolution