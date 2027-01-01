# Campaigns 🟡 PREVIEW - Marketing

> **Multi-channel campaign management**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/campaigns-screen.svg" alt="Campaigns Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Campaigns is the marketing campaign manager in General Bots Suite. Create, schedule, and track campaigns across Email, WhatsApp, and Social channels. Design templates, manage contact lists, and analyze performance with open rates, click rates, and conversion metrics.

---

## Features

### Campaigns

| Action | Description |
|--------|-------------|
| Create | Start a new campaign |
| Schedule | Set future delivery date/time |
| Pause | Temporarily halt delivery |
| Resume | Continue paused campaign |
| Cancel | Stop and archive campaign |
| Duplicate | Clone an existing campaign |
| A/B split | Plan variant A, variant B and a no-contact holdout with a versioned, reproducible allocation |

### Channels

| Channel | Capabilities |
|---------|-------------|
| Email | HTML templates, attachments, tracking |
| WhatsApp Business | Cloud API broadcast to list contacts (`whatsapp`); templates in Message Templates; not WhatsApp Channel posts |
| Social | Shared **Publish to destinations** panel for connected external destinations; recipient-list send stays Email, WhatsApp and Instagram |
| SMS | Text message campaigns |
| Push | Browser push notifications |

The WhatsApp option is the WhatsApp Business Cloud API broadcast/template path
for recipient-list contacts; posting to WhatsApp Channels is unsupported
(verified 2026-12-27, see [WhatsApp Channel](../../06-channels/whatsapp-channel.md)).

### Publishing destinations

The Publish dialog lists destinations available through Integrations in the
active workspace. When the sign-in session points to the gateway default,
Campaigns asks Integrations for the workspace bot. Check the destination
names and media limits before submitting. Review the receipt for each
destination and use Retry on a failed receipt to leave successful deliveries
untouched. Local deterministic test destinations never contact a public
platform. Recipient-list delivery uses its own controls.

The shared contract validates captions, assets, targets and capabilities
before enqueueing, sends one outbox request per selected destination with a
stable idempotency key per source, destination and content, and rejects
changed content under an existing key. Retry only requeues failed receipts and
rechecks the workspace connection; published siblings are never resent.

Implemented destinations are LinkedIn Organic, Threads, Bluesky, Telegram,
Google Business Profile, Mastodon, Reddit and Discord. Google Business Profile
and Reddit reject unsupported video explicitly; Reddit requires a post title
and Google Business Profile accepts one public HTTPS photo with an optional
call-to-action link. Pinterest and the other declared-only capability rows do
not have a shared publishing worker adapter yet and must not be treated as
verified destinations.

All of these rows are covered by offline provider-double tests only. Live UAT
for every implemented destination is blocked on real provider credentials and
app access: LinkedIn OAuth member/organization consent, a Meta Threads app
with `threads_basic`/`threads_content_publish`, a Bluesky handle and app
password, a Telegram bot token with channel admin rights, a Google
`business.manage` grant with a verified location, a public Mastodon instance
token, a Reddit OAuth app with subreddit posting permission, and a Discord bot
token or webhook with a writable channel. See
[Integrations — Publishing destinations](integrations.md#publishing-destinations)
for the per-destination matrix, unsupported-media decisions and exact
blockers.
Worker-published destinations are LinkedIn Organic, Threads, Bluesky, Telegram, Google Business Profile, Mastodon, Reddit and Discord. The capability matrix also lists the older Instagram, Facebook Pages, TikTok and YouTube rows, plus Pinterest; destinations without a worker adapter remain queued rather than reporting a false send. WhatsApp Channel publishing, Kwai and organic Snapchat are not destinations (see [WhatsApp Channel](../../06-channels/whatsapp-channel.md) and [Snapchat](../apps/snapchat.md)).

### Templates

The channel message-template catalog is the **Templates tab inside Campaigns**;
there is no standalone Templates app. Each row is a `marketing_templates`
record with a name, channel, subject, body and optional AI prompt.

| Action | Description |
|--------|-------------|
| Browse | Templates tab, filtered by channel (All, Email, WhatsApp, Social, Bot, Notification) |
| Search | Filter by template name or body text |
| Variables | Insert `{{contact.name}}`, `{{contact.email}}`, `{{company}}`, … into the body |
| Channel tabs | Switch the template channel without leaving the editor |
| Live preview | Side-by-side rendered preview with synthetic values; unresolved `{{tokens}}` are highlighted before saving |
| Duplicate | Copy a template and edit the copy |
| Import / Export | Export the catalog as JSON; import posts each record back |
| Use in campaign | Prefills the campaign editor with the template channel, subject and body |
| Impact preview | Before a content change is saved, groups the scheduled campaigns by delivery state and pinned content version, shows each pinned rendition beside the proposed one, flags changed/unmapped variables and approvals, and re-pins only after explicit confirmation |

The tab is addressable directly as `/campaigns?tab=templates`. A saved
`/templates?template=<id>` link (optionally `mode=preview`) redirects to the same
tab with the template open, and the `app://templates?template_id=<id>` deep link
resolves there through the retired-app alias.

The editor (`botui/ui/suite/templates/templates-editor.js`,
`templates-editor-preview.js` and `templates-editor-fullpreview.js`) keeps
channel tabs, inserts a variable chip at the current caret of the body or
subject by click, Enter or drag, and renders a live preview beside the form.
Variables resolve through the shared sample values in
`templates-editor-preview.js`, scoped to the available-variable catalog; a token
outside it is marked in the preview and counted as unresolved. The full preview
opened from a template card resolves the subject and body the same way and
repeats the unresolved list. The header shows the record's revision
(`updated_at`) and an "Unsaved changes" marker; a saved campaign keeps the
template id it was built from. A preview never sends a message.

A scheduled campaign also keeps the subject/body snapshot it was scheduled with
(`marketing_campaigns.metrics.subject` / `metrics.body`), and the durable worker
sends that snapshot. A template content change is therefore a preview, not a
silent cascade: the impact card groups the affected campaigns by delivery state
and pinned content fingerprint, diffs each pinned rendition against the draft,
and flags changed variables, tokens outside the catalog and an existing
approval. `GET /api/xrm/templates/:id/impact` returns the live template plus each
affected campaign's pinned snapshot and version. Only an explicit confirmation
re-pins the snapshots (`repin_affected`); the card itself never sends or
enqueues. There is no template revision table and no per-version approval
record: a confirmed edit moves content forward and leaves the campaign's
approval record untouched.

### Lists

| Feature | Description |
|---------|-------------|
| Segments | Filter contacts by criteria |
| Tags | Categorize contacts |
| Import | CSV/JSON contact import |
| Export | Download contact lists |
| Merge | Combine multiple lists |
| Deduplicate | Remove duplicate contacts |

### Live audience and preview

The campaign workspace keeps the editable message beside a recipient preview.
Choosing an audience list calls `POST /api/xrm/lists/{id}/preview` and shows the
**eligible** count next to the count **excluded by consent**, plus the first
five eligible recipients. Static lists preview their frozen membership rows
with the same consent and suppression rules as the send path; dynamic lists
preview their stored segment. The count is recalculated whenever the list
changes and is stored with the draft as `metrics.list_id` and `metrics.audience`.
The New Campaign form injects its localized fields after the document slot is
ready, so the dialog never opens as an empty overlay; standalone state banners
are hidden unless the recovery controller sets a real loading, error or
permission state.

Validation is inline, not a browser alert:

| Condition | Effect |
|---|---|
| Empty message content | Scheduling is blocked; the draft still saves |
| Preview denied (401/403) | Scheduling is blocked |
| Preview unavailable | Scheduling is blocked until the service returns |
| Approval exists and the subject, body or list changed | *Approval out of date* — scheduling is blocked until a new review is requested |

Publishing a campaign requires an explicit **live delivery** confirmation; the
editor preview is the only test surface. Errors keep the draft and the dialog
open, and the contextual Chat handoff passes only the campaign revision and
aggregate audience counts (never recipient addresses). Each publish carries a
client-generated `idempotency_key`: a retry after a lost response returns the
first result instead of sending again, while a new publish intent gets a new key
and does fan out again.

### A/B split with a holdout

The campaign workspace can plan a controlled experiment before a send. The
panel (`botui/ui/suite/js/campaigns/10_experiment.js`,
`11_experiment_ui.js`, `12_experiment_panel.js`, styles in
`campaigns/campaigns-experiment.css`) splits the frozen list membership into
variant A, variant B and a no-contact holdout.

| Rule | Behaviour |
|---|---|
| Version | The plan version hashes the variants, weights, conversion metric and list id (`v` + 8 hex digits), so editing a variant invalidates the preview |
| Order | Contact ids are deduplicated and ordered by an FNV-1a hash of the plan version and contact id; shuffling the source never moves a contact |
| Quotas | Declared weights use the largest-remainder method (ties in A, B, no-contact order); 45/45/10 over 1,000 contacts is exactly 450/450/100 |
| Denominators | The panel reads `GET /api/xrm/lists/{id}/members` and rechecks the frozen count against the live segment preview, blocking allocation while the two disagree |
| Review | Saving records `metrics.experiment.version` as `reviewed_version` and the roster hash; a changed version or roster marks the plan stale and blocks the publish dialog |
| Outcomes | Outcomes supplied for the three groups show assigned, sent, conversions, conversion rate and the Wilson 95% interval per group |

The comparison never declares a winner before the conversion window closes,
while either message arm is under the minimum sample (100 assigned contacts),
or when the pooled treatment does not beat the holdout. The holdout has no
send, so its opens and clicks stay `—` ("not measurable without a send"); only
external conversions are comparable.

The panel is a planning and review surface: it never sends, publishes or calls
a model. Copy lives in `botlib/locales/<locale>/campaigns-experiment.ftl` for
all ten shipped catalogs.

Publishing an experiment-enabled campaign honours the reviewed plan on the
server. The plan version, reviewed version, roster hash, weights, saved list
and variant B copy are validated before the fan-out: a stale plan, changed
eligible set or different list is refused with a conflict instead of sending
to the whole audience. Variant A receives the campaign content, variant B
receives the saved variant B subject/body, and holdout contacts are recorded
as `experiment_holdout` skips with an audit event and receive no message. The
publish response reports the assigned `a`, `b` and `holdout` counts under
`experiment`.

### Sample data and fixture

`POST /api/xrm/campaigns/fixture` (administrator only) seeds an idempotent,
branch-scoped sample dataset for the three MVP flows: two static lists with
fictional `@example.com` contacts (one consent-suppressed), email and WhatsApp
templates, sent email and WhatsApp campaigns with recipient delivery states,
events, opens and clicks, a draft campaign, a suppression row and a reviewed
A/B holdout experiment with outcomes. Rows use deterministic UUIDv5 ids from
the branch and `ON CONFLICT DO NOTHING`, so rerunning returns zero inserted
rows, never duplicates or overwrites edits, and never performs an outbound
send. The dedicated sample branch also auto-seeds through
`campaign::fixture::ensure_sample_fixture` on its first Campaigns API access,
so a fresh sample tenant has the lists, templates, campaigns and metrics
ready without an extra manual step.

### Analytics

| Metric | Description |
|--------|-------------|
| Open Rate | Percentage of emails opened |
| Click Rate | Percentage of links clicked |
| Conversion | Goal completion rate |
| Bounce Rate | Failed delivery percentage |
| Unsubscribe | Opt-out rate |
| Revenue | Attributed sales |

The Monitor table and its aggregate strip report **measured activity only**. A
campaign or Instagram post whose platform supplies no counters shows
`Not measured` in each missing column, and the strip adds an "unmeasured —
totals are partial" note. A reported zero stays a zero: a draft, scheduled or
published record never inherits a send from the mere fact that it exists.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | New campaign |
| `Ctrl+S` | Save draft |
| `Ctrl+P` | Preview campaign |
| `Ctrl+Enter` | Send/Schedule |
| `Escape` | Cancel editing |
| `Tab` | Next field |
| `Ctrl+Shift+T` | Open template selector |

---

## Campaigns via Chat

### Creating an Email Campaign

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create an email campaign for our summer sale</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📧 Campaign created: <strong>Summer Sale 2025</strong></p>
      <p>Channel: Email</p>
      <p>Subject: "Summer Sale - Up to 50% Off!"</p>
      <p>Recipients: 2,450 contacts</p>
      <p>Schedule: Draft (not yet scheduled)</p>
      <p>[Edit Campaign] [Choose Template] [Schedule]</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Viewing Campaign Performance

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show campaign performance</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📊 <strong>Campaign Performance</strong></p>
      <p><strong>Summer Sale 2025</strong> (Email)</p>
      <p>• Sent: 2,450 | Delivered: 2,412 (98.4%)</p>
      <p>• Opened: 1,205 (49.8%)</p>
      <p>• Clicked: 387 (15.9%)</p>
      <p>• Converted: 94 (3.8%)</p>
      <p>• Revenue: $12,450</p>
      <p>[View Details] [A/B Test] [Create Follow-up]</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

### Scheduling a Campaign

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Schedule the summer sale for tomorrow at 9am</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>⏰ Campaign scheduled:</p>
      <p><strong>Summer Sale 2025</strong></p>
      <p>Send time: June 16, 2025 at 9:00 AM</p>
      <p>Timezone: America/Sao_Paulo</p>
      <p>Recipients: 2,450 contacts</p>
      <p>[Modify Schedule] [Cancel] [Preview Email]</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
</div>

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/xrm/campaigns` | GET | List all campaigns |
| `/api/xrm/campaigns` | POST | Create new campaign |
| `/api/xrm/campaigns/:id` | GET | Get campaign details |
| `/api/xrm/campaigns/:id` | PUT | Update campaign |
| `/api/xrm/campaigns/:id` | DELETE | Delete campaign |
| `/api/xrm/campaigns/:id/send` | POST | Send/Schedule campaign |
| `/api/xrm/campaigns/:id/publish` | POST | Publish to the selected channels (optional `idempotency_key` replays a prior result; honours the reviewed A/B holdout plan) |
| `/api/xrm/campaigns/fixture` | POST | Seed the deterministic branch-scoped Campaigns MVP sample fixture (administrator only) |
| `/api/xrm/campaigns/:id/control/:action` | POST | Pause, resume or stop the campaign |
| `/api/xrm/campaigns/:id/recipients` | GET | Get campaign recipients |
| `/api/xrm/metrics/campaign/:id` | GET | Get campaign analytics |
| `/api/xrm/templates` | GET | List message templates for the signed-in branch (Templates tab) |
| `/api/xrm/templates` | POST | Create a message template |
| `/api/xrm/templates/:id` | PUT | Update a message template |
| `/api/xrm/templates/:id` | DELETE | Delete a message template |
| `/api/xrm/templates/:id/impact` | GET | Scheduled campaigns still using the template, with pinned snapshot/version |
| `/api/xrm/lists` | GET | List contact lists |
| `/api/xrm/lists` | POST | Create contact list |
| `/api/xrm/lists/:id/members` | GET | Frozen list membership used to allocate an A/B split |

### Create Campaign Request

```json
{
    "name": "Summer Sale 2025",
    "channel": "email",
    "subject": "Summer Sale - Up to 50% Off!",
    "list_id": "list-abc",
    "template_id": "tpl-123",
    "schedule": null,
    "content": {
        "html": "<h1>Summer Sale</h1><p>Up to 50% off all items!</p>",
        "text": "Summer Sale - Up to 50% off all items!"
    },
    "settings": {
        "from_name": "Marketing Team",
        "from_email": "sales@company.com",
        "reply_to": "support@company.com"
    }
}
```

### Campaign Response

```json
{
    "id": "campaign-789",
    "name": "Summer Sale 2025",
    "channel": "email",
    "status": "sent",
    "subject": "Summer Sale - Up to 50% Off!",
    "recipients": 2450,
    "stats": {
        "delivered": 2412,
        "opened": 1205,
        "clicked": 387,
        "converted": 94,
        "bounced": 38,
        "unsubscribed": 12
    },
    "revenue": 12450.00,
    "scheduled_at": "2025-06-16T09:00:00Z",
    "sent_at": "2025-06-16T09:00:05Z",
    "created_at": "2025-06-15T09:00:00Z"
}
```

---

## Configuration

Campaigns settings can be configured in `config.csv`:

```csv
key,value
default-sender-name,Marketing Team
default-sender-email,marketing@company.com
max-recipients,50000
send-rate-limit,1000/hour
tracking-enabled,true
```

---

## Troubleshooting

### Campaign Not Sending

1. Verify sender email is verified
2. Check contact list isn't empty
3. Ensure scheduled time hasn't passed
4. Review bounce rate for delivery issues

### Low Open Rates

1. Check subject line quality
2. Verify sender reputation
3. Review send time optimization
4. Test different subject lines

### Analytics Not Updating

1. Allow 24 hours for full tracking
2. Verify tracking pixels are enabled
3. Check that recipients haven't blocked images
4. Review analytics processing queue

---

## Sending & Execution

Campaign execution is a real backend flow (not a stub). When you trigger a send the server:

1. Resolves recipients — either the explicitly requested contact ids, the
   members of a list, or the recipients already linked to the campaign.
2. Loads the template subject/body (or falls back to the campaign settings).
3. Dispatches each recipient through the configured channel transport
   (SMTP mail for email campaigns, the WhatsApp Graph API for WhatsApp).
4. Marks each `marketing_recipients` row as `sent` (or `failed` with the
   transport error), records it in `email_tracking`, and rolls the counts
   into the campaign metrics.

A send with no resolvable recipients returns an explicit client error rather
than a not-implemented response.

## EML Archive

Every sent or attempted campaign email writes a self-contained RFC 5322/MIME
`.eml` snapshot in the open IETF format (not MSG). The snapshot is stored per
recipient in `marketing_recipients.response.eml_snapshots` and the latest
snapshot is mirrored into `marketing_campaigns.email_eml` for compatibility.
Each snapshot records its correlation metadata: organization/branch/bot,
campaign ID, run ID, `marketing_recipients` recipient ID and contact ID,
recipient address, template ID/revision, provider message ID, delivery status,
captured timestamp, MIME `Message-ID`, size and SHA-256. Credentials and
credential-like headers are stripped before the `.eml` is stored.

The `.eml` contains the exact headers and body handed to the mail transport
(`multipart/alternative` text/plain + text/html; `multipart/related` with
base64 `Content-ID` inline parts when assets were archived). External image and
stylesheet URLs are extracted from the HTML into an asset manifest with URL,
kind, fetch status (`archived`, `not_archived`, `skipped_policy`,
`skipped_size`, `fetch_failed`), content type, SHA-256, size and timestamp.
Assets within policy and size limits (512 KiB each, 2 MiB total, 16 assets) are
embedded as `cid:` parts so the archived message still renders after the
original external URL changes or disappears; tracking-pixel/unsubscribe URLs
are recorded as `not_archived` with reason `tracking_endpoint`.

Retention and legal hold come from campaign metrics (`retention_days`,
`legal_hold`, or nested `archive`/`eml_archive`/`retention`). Expired snapshots
are purged when archive endpoints are read; a legal hold blocks campaign or
contact deletion with `409`, and deleting a campaign otherwise purges its
snapshots and asset manifests. Deleting a contact through
`DELETE /api/xrm/lists/contacts/:contact_id` removes its list memberships, its
non-held archived emails via `purge_contact_archive`, and the contact row itself;
snapshots under legal hold are preserved.

Campaign Studio exposes **View EML** and **Download EML** actions on email rows:

- `GET /api/xrm/campaigns/:id/eml` downloads an `.eml` attachment (`message/rfc822`),
  optionally filtered by `recipient_id`, `contact_id`, `email`, `message_id` or
  `run_id`. Without a filter it returns the exact latest stored snapshot bytes
  with the `X-Campaign-EmL-Sha256` integrity header.
- `GET /api/xrm/campaigns/:id/eml/snapshots` lists correlated metadata and asset
  manifests (without EML bodies) for the campaign and the same filters.
- `GET /api/xrm/campaigns/:id/eml/render` returns the archived HTML with embedded
  assets rewritten to `data:` URIs for the sandboxed **View EML** preview.

The Campaigns MVP fixture seeds deterministic snapshots for its sent email rows
so the viewer and download path work offline without a provider.

## Campaign via Chat

The `drive.archive` command keeps the drive inbox tidy by moving invoice-like
files into an archive folder, and `payroll.diagnosis` aggregates a branch's
monthly invoice totals as the ledger basis for payroll:

```json
{ "__api_call__": { "name": "drive.archive", "params": { "source": "inbox", "destination": "faturas/2026" } } }
{ "__api_call__": { "name": "payroll.diagnosis", "params": { "period": "2026-08" } } }
```

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Mail](./mail.md) - Email sending
- [CRM](./crm.md) - Contact management
- [Tax](./tax.md) - Service tax calculation
- [BASIC SEND MAIL Keyword](../../04-basic-scripting/keyword-send-mail.md) - Script integration
