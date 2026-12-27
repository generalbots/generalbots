# Lists 🟡 PREVIEW - Marketing Lists

> **Contact segments & lists**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/lists-screen.svg" alt="Lists Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Lists is a contact management and segmentation system within General Bots Suite.
It stores static lists with manually edited membership and dynamic lists whose
structured segment rules are persisted and materialized on refresh. The
workspace has All Lists / Static / Dynamic tabs, a name search, an import
dialog, a segment builder and a selected-list detail panel.

---

## Features

### Lists

| Action | Description |
|--------|-------------|
| **Create** | `New List` opens a dialog with *List name*, *List type* (Static/Dynamic) and, for dynamic lists, *Query (for dynamic lists)* plus the structured segment builder |
| **Edit** | Opens the same dialog pre-filled from the list, including its stored `criteria` segment |
| **Delete** | Confirmation reads "Delete this list? This action cannot be undone." Deletes the list and its membership rows |
| **Open** | Selecting a card shows the detail panel with type, member count, rule, description, updated date, and Edit / Members / Export / Delete actions |

List names are trimmed and limited to 100 characters; list type must be `static`
or `dynamic`. A static list cannot carry a segment rule (`400 Static lists
cannot have a segment rule.`). A dynamic list persists its structured segment
in `criteria`; when only legacy `query_text` is supplied it is compiled into the
legacy segment model. Changing a list to static clears `query_text` and
`criteria`. There is no clone or merge action.

### Static Lists

| Feature | Description |
|---------|-------------|
| **Manual Add** | The Members dialog searches the branch contact pool after at least two characters and lets you add by e-mail |
| **Bulk Add** | The contact picker marks contacts already in the list and adds selected contacts sequentially |
| **Remove** | Removes a single membership or selected memberships; the contact row and its other lists stay untouched |
| **Search / Filter** | Filter by name or e-mail and by All / Subscribed / Unsubscribed, with a shown/unique member count |
| **Undo** | Per-list, per-session undo stack reverses the last membership operation (add or remove) |
| **Counts** | Member and contact counts are recomputed from membership rows on every write |

### Dynamic Lists

The **Segment builder** dialog ("Define who belongs to an audience, preview the
result, then save it as a list.") authors nested **All conditions (AND)** /
**Any condition (OR)** groups. Groups can be nested up to three levels; an
empty group or condition without a value is rejected, and `within_days`
requires a positive whole number of days.

| Field group | Fields and operators |
|-------------|----------------------|
| Contact fields | First name, Last name, Email, Company, City, Country — `is`, `is not`, `contains`, `does not contain` |
| Tags | Tags — `contains`, `does not contain`; a value matches a whole tag, not a substring |
| Owner | Owner — `is`, `is not` |
| Lifecycle status | Active, Inactive, Lead, Prospect, Customer, Archived — `is`, `is not`, `is one of`, `is not one of` |
| Deal | Deal value (number) — `is`, `is not`, greater/less comparisons; Deal stage (Opportunity, Won, Lost) — `is`, `is not`, `is one of`, `is not one of` |
| Activity | Last activity — `is before`, `is after` (RFC 3339 or `YYYY-MM-DD`); `is within the last N days` (positive number) |
| Consent per channel | Email, SMS, Push, WhatsApp consent — `is`, `is not` against Opted in, Opted out, Unknown |
| List membership | List membership — `is one of`, `is not one of` |

The preview calls `POST /api/xrm/segments/preview` and reports matched and
suppressed counts plus the first ten non-suppressed matches. Sample rows are
shown only in an explicit demo/sample session and are labelled
`SAMPLE DATA — OFFLINE ESTIMATE (not from server)`; otherwise a failed preview
is labelled "Preview unavailable — access denied" or "Preview unavailable — no
server response", never as live data. Saving the builder posts a dynamic list
with its recursive segment; the server accepts both that wire shape and the
legacy flat shape and normalizes it, and the dialog reports a failed save
inline.

Refreshing a dynamic list (`POST /api/xrm/lists/:id/refresh`) replaces its
membership with the current eligible, non-suppressed contacts, updates the
member counts, records `criteria.meta` (query hash, member count, last refresh
time) and reports matched, suppressed, member counts and drift. Refresh and
preview of a stored rule refuse static lists with `400`; preview is
side-effect-free and never writes membership rows. There is no background
auto-update beyond calling refresh.

### Membership editing

`GET/POST /api/xrm/lists/:id/members` and
`DELETE /api/xrm/lists/:id/members/:contact_id`
(`botserver/crates/botmarketing/src/list_members.rs`) edit membership only:
removing somebody from a list deletes the list-membership row and never
modifies the contact or its other lists. Adding accepts a contact id or an
e-mail address; a new e-mail creates the branch contact, normalize-lowercases
it, and invalid or non-deliverable addresses (empty, missing domain, whitespace,
comma/semicolon, angle brackets or control characters) are rejected with `400`.
Writes are transactional and idempotent, returning `added`/`duplicate`,
`removed`, `suppressed` and `unique_count`; when the contact is unsubscribed or
the branch has an e-mail suppression row, the contact is marked unsubscribed and
the response reports `suppressed: true`. The contact search endpoint requires at
least two characters and returns at most 20 branch contacts.

The member panel filters (All / Subscribed / Unsubscribed, search query),
selection and undo history are kept per list for the session. Its controls carry
icons, text labels and `aria-keyshortcuts`; closing the panel restores focus to
the control that opened it. **Ask why** rechecks access, then opens the Chat
handoff with only the list name, member count, selection count and rule summary
(member details never leave the app).

### Import CSV

The import dialog ("Import contacts to list") selects a target list and a CSV
file, and is previewed before anything is written
(`botui/ui/suite/lists/modules/09_membership_import.js`). The browser parses
quoted CSV fields and classifies rows into **included** (ready to import),
**duplicates** (repeated in the file or already in the list), **suppressed**
(the existing list contact already opted out; labelled "already opted out; kept
suppressed") and **invalid** (no usable e-mail). The preview names the file, the
time it was calculated and has one selectable count per class; each count opens
its rows with a safe reason. **Import N rows** posts only ready rows
sequentially; the result reports imported, failed and unique member counts, plus
duplicates and suppressed counts returned by the API when present. Failed rows
stay in a retryable list without re-uploading the file, and **Undo import**
removes exactly the memberships that this import added without touching
unrelated memberships.

### Export CSV

The card and detail **Export** action requests `GET /api/xrm/lists/:id/members`
and downloads the list's actual members as CSV with columns
`Name,Email,Subscribed`, quoted and prefixed with `'` when a cell begins with
`=`, `+`, `-`, `@`, tab or carriage return; the filename is the sanitized list
name plus `.csv`. A failure shows "Could not export this list." The toolbar
Export downloads a client-side `lists-export.csv` of the loaded lists with
columns `Name,Type,Members`. There is no filtered export, column picker,
schedule, Excel or JSON export.

---

## Keyboard Shortcuts

Shortcuts below apply to the open Members dialog unless noted (typing in an
input, textarea, select or content-editable element suppresses them).

| Shortcut | Action |
|----------|--------|
| `/` | Focus member search |
| `U` | Undo the last membership change |
| `A` | Ask why in Chat |
| `R` | Remove selected members |
| `Ctrl`/`Cmd`+`Enter` | Add selected contacts |
| `Enter` / `Space` on a focused list card | Open the list detail panel |
| `Esc` | Close the members, list, delete, import or segment-builder dialog |

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/xrm/lists` | GET | List branch lists |
| `/api/xrm/lists` | POST | Create static or dynamic list; validate name, type and segment |
| `/api/xrm/lists/:id` | GET | Get list details |
| `/api/xrm/lists/:id` | PUT | Update list name/type/query/segment; static lists reject a segment |
| `/api/xrm/lists/:id` | DELETE | Delete list and its membership rows (`404` if not in branch) |
| `/api/xrm/lists/:id/preview` | POST | Side-effect-free preview of the stored or supplied segment, counts and drift |
| `/api/xrm/lists/:id/refresh` | POST | Materialize eligible membership and update snapshot metadata (dynamic only) |
| `/api/xrm/lists/segment/fields` | GET | Segment field catalog |
| `/api/xrm/segments/preview` | POST | Validate and preview a recursive wire segment (`matched`, `suppressed`, `matches`) |
| `/api/xrm/lists/contacts/search` | GET | Search branch contacts for the picker (`q` length >= 2, limit 20) |
| `/api/xrm/lists/:id/members` | GET | List members with `subscribed` and `unique_count` |
| `/api/xrm/lists/:id/members` | POST | Add membership by `contact_id` or `email`; returns `added`, `duplicate`, `suppressed`, `unique_count` |
| `/api/xrm/lists/:id/members/:contact_id` | DELETE | Remove membership only; returns `removed`, `contact_id`, `unique_count` |

---

## Related Pages

- [Campaigns](campaigns.md) — Marketing campaign execution
- [CRM](crm.md) — Customer relationship management
- [Templates](templates.md) — Content templates
- [Analytics](analytics.md) — Contact analytics
