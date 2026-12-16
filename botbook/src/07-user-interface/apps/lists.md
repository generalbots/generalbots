# Lists 🟡 PREVIEW - Marketing Lists

> **Contact segments & lists**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/lists-screen.svg" alt="Lists Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Lists is a contact management and segmentation system within General Bots Suite. Create, manage, and segment contact lists for marketing campaigns, communications, and analytics. Lists supports both static manual lists and dynamic rules-based segments for automated contact management.

---

## Features

### Lists

| Action | Description |
|--------|-------------|
| **Create** | Build new contact lists |
| **Edit** | Modify list properties and members |
| **Delete** | Remove unused lists |
| **Clone** | Duplicate lists for similar segments |
| **Merge** | Combine multiple lists into one |

### Static Lists

| Feature | Description |
|---------|-------------|
| **Manual Add** | Add contacts one by one |
| **Bulk Add** | Select multiple contacts |
| **Remove** | Remove specific contacts |
| **Sort** | Order by name, date, or custom field |
| **Filter** | Find contacts within list |

### Dynamic Lists

| Feature | Description |
|---------|-------------|
| **Rules-Based** | Define inclusion criteria |
| **Auto-Update** | Contacts added/removed automatically |
| **Complex Logic** | AND/OR conditions |
| **Real-Time** | Instant segment updates |
| **Preview** | See matching contacts before saving |
| **Structured segment builder** | Dynamic lists are authored as nested AND/OR conditions over contact fields, tags, owner, lifecycle, deal data, consent per channel and list membership. The preview reports matched and suppressed recipients; when the preview endpoint is absent the result is labelled as an offline sample estimate, not live data |

### Import CSV

The import is previewed before anything is written
(`botui/ui/suite/lists/modules/07_membership.js`). The file is parsed in the
browser and classified into rows ready to import, duplicates (repeated inside
the file or already in the list), suppressed rows (the contact already opted
out) and invalid rows (no usable e-mail). The preview names the file, the time
it was calculated and one selectable count per class; each count opens its
rows with a safe reason. Only ready rows are posted; a failure is kept in a
retryable list, and the result can undo exactly the memberships the import
added without touching an unrelated subscription.

| Feature | Description |
|---------|-------------|
| **Upload** | File picker |
| **Source** | File name and calculation time |
| **Validation** | Invalid rows are listed separately, never imported |
| **Duplicate Handling** | Duplicates are counted and skipped |
| **Suppression** | Already opted-out contacts stay suppressed, never imported |
| **Retry** | Failed rows can be retried without re-uploading the file |
| **Undo** | Removes only the memberships added by this import |
| **Result** | Imported, failed and unique member counts |

### Membership editing

`GET/POST /api/xrm/lists/:id/members` and
`DELETE /api/xrm/lists/:id/members/:contact_id`
(`botserver/crates/botmarketing/src/list_members.rs`) edit membership only: the
contact row and its other lists are never modified by removing somebody from a
list. The member panel offers a search field, status filter chips (all,
subscribed, unsubscribed), a contact picker that marks contacts already in the
list, bulk removal and an undo button that applies the inverse membership
operation. Filters, selection and undo history are kept per list for the
session. Frequent commands carry an icon and a text label with keyboard
equivalents (`/` search, `U` undo, `A` ask, `R` remove selected,
`Ctrl`/`Cmd`+`Enter` add selected), and closing the panel restores focus to the
control that opened it. The panel's "Ask why" button hands the list reference,
member count, selection count and rule summary to Chat as an editable draft —
it never sends automatically.

### Export CSV

| Feature | Description |
|---------|-------------|
| **Full Export** | Download entire list |
| **Filtered Export** | Export based on criteria |
| **Custom Fields** | Select specific columns |
| **Schedule** | Automated export schedules |
| **Format** | CSV, Excel, or JSON |

### Segments

| Feature | Description |
|---------|-------------|
| **Create Segment** | Define audience segments |
| **Combine** | Union/intersection of lists |
| **Exclude** | Remove contacts from segments |
| **Track** | Monitor segment changes |
| **Analytics** | Segment performance metrics |

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `G` then `L` | Go to Lists |
| `N` | Create new list |
| `I` | Import CSV |
| `E` | Export list |
| `/` | Focus search |
| `Ctrl+A` | Select all contacts |
| `Del` | Remove selected |
| `Esc` | Close modal |

---

## Lists via Chat

### Creating a List

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a list</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📋 New List Created</p>
      <p>✅ List ready</p>
      <p>📝 Name: Untitled List</p>
      <p>📌 Type: Static</p>
      <p>👥 Contacts: 0</p>
      <p>🔧 Edit to add contacts and configure</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Importing Contacts

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Import contacts from CSV</p>
      <div class="wa-time">09:05</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📥 CSV Import Ready</p>
      <p>📤 Upload your CSV file</p>
      <p>📋 Supported columns:</p>
      <p>- email, name, phone, company</p>
      <p>- Custom fields supported</p>
      <p>🔧 I'll help map columns after upload</p>
      <div class="wa-time">09:05</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/lists` | GET | List all lists |
| `/api/lists` | POST | Create new list |
| `/api/lists/:id` | GET | Get list details |
| `/api/lists/:id` | PUT | Update list |
| `/api/lists/:id` | DELETE | Delete list |
| `/api/lists/:id/contacts` | GET | Get list contacts |
| `/api/lists/:id/contacts` | POST | Add contacts to list |
| `/api/lists/:id/contacts/:contactId` | DELETE | Remove contact |
| `/api/lists/import` | POST | Import CSV |
| `/api/lists/:id/export` | GET | Export list |
| `/api/lists/segments` | GET | List all segments |

---

## Related Pages

- [Campaigns](campaigns.md) — Marketing campaign execution
- [CRM](crm.md) — Customer relationship management
- [Templates](templates.md) — Content templates
- [Analytics](analytics.md) — Contact analytics