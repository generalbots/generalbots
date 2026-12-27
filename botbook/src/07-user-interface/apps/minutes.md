# Minutes 🟡 PREVIEW - Meeting Minutes

> **Embedded surface (#3377).** Minutes is rendered inside Meet's meeting
> details and is no longer a standalone launcher tile. The Minutes app itself
> still opens from `app://minutes`, the meeting card's *Abrir Minutes* button
> and the searchable historical/unlinked tabs.

> **Meeting transcripts, minutes documents, actions, attendance and signature approval**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/minutes-screen.svg" alt="Minutes Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Minutes manages scheduled meetings, meeting transcripts, minutes documents,
action items, attendance confirmation and signature approval in one app surface.
Its owned API routes scope every row to the caller's workspace branch.

### Header and narrow windows

The header keeps its meeting tasks — schedule meeting, new action, record
attendance, create minutes, add transcript, signature and refresh — inside the
app pane. A 550 px window on a wide desktop and a 390 px phone wrap the tasks
under the title instead of scrolling sideways; every task stays reachable by
keyboard and touch with a 44 px target, and the meeting content keeps its own
vertical scroll. The labels come from the locale catalogues, so the layout
follows the translated text.

---

## Features

### Upcoming meetings

| Capability | Description |
|------------|-------------|
| Meetings list | `GET /api/minutes/meetings` returns the branch's meetings ordered by meeting date |
| Schedule meeting | The header dialog posts `POST /api/minutes/forms/meeting` with a required title, date and time; the date and time combine in UTC and duration defaults to 30 minutes |
| Meeting lifecycle | `POST /api/minutes/forms/meeting/start/:id` marks a meeting `in_progress` (creating it for the branch if absent); `PATCH /api/minutes/forms/meeting/:id` updates its title or status |

### Transcripts

| Capability | Description |
|------------|-------------|
| Transcript list | `GET /api/minutes/transcripts` unions final Meet recording transcriptions (`meeting_transcriptions`) with `minutes_transcripts` for the branch, returning source, meeting, title, language, word count and content |
| Add transcript | The header **Add transcript** dialog posts `POST /api/minutes/forms/transcript` with meeting UUID, content and language |
| Validation | A non-UUID meeting id or blank content returns `400`; a meeting not present in the caller's branch returns `404` |
| Language | Language tags normalize to the ten shipped catalogues (`pt-BR`, `en-US`, `es`, `fr`, `de`, `it`, `ja`, `ko`, `ru`, `zh-CN`); an empty, unknown or base tag falls back by language (`en`→`en-US`, `pt`→`pt-BR`, `zh`→`zh-CN`) and otherwise to `pt-BR` |
| Deduplication | Submitting exact content that already exists for the same branch and meeting returns the existing transcript id with `duplicate: true` instead of adding another row; a new transcript links its id as `transcript_id` on the meeting |
| CSV export | `GET /api/minutes/transcripts/export` returns the branch's transcripts as an attachment named `minutes-transcripts.csv` with `Cache-Control: no-store`; the Transcripts tab exposes the **Export CSV** button |

### Minutes documents

| Capability | Description |
|------------|-------------|
| Create minutes | The header **Create minutes** dialog posts `POST /api/minutes/forms/document` with a required title, optional meeting UUID, kind (default `minutes`) and content; blank title or an invalid meeting id returns `400`, and a matching submission (branch, title, kind and meeting) within two minutes returns the existing id with `duplicate: true` |
| Edit | `PUT /api/minutes/documents/:id` updates title or content (at least one required), trims and validates the title, bumps `version` and returns it; the document must belong to the caller's branch |
| Approval | `POST /api/minutes/documents/:id/approve` sets status `approved`, increments `version` and returns it for a document in the caller's branch; the row's Approve action is intercepted by `minutes-actions.js` and routed to this owned endpoint instead of the legacy fragment route |
| Export | `GET /api/minutes/documents/:id/export?format=txt\|md\|csv\|docx\|pdf` (default `txt`) renders the document with metadata and escaped content, asserts the matching content type, and returns an attachment with `Cache-Control: no-store`; unknown formats return `400`; each document row receives export format controls |
| Inline capture | Records a decision and assigns a follow-up (owner, due date) inside Meet's meeting details |
| Live notes | The device saves drafts for the signed-in workspace, bot and meeting. Drafts expire after seven days by default. Older notes without a verified workspace stay out of the editor. |
| Draft protection | Converting a selection asks before replacing unfinished work. Undo restores the previous values. |

### Actions

| Capability | Description |
|------------|-------------|
| List | `GET /api/minutes/actions` returns the caller branch's action items (newest first, limit 200) with `due` as an ISO date and `due_at` as an RFC 3339 timestamp; the Actions tab loads this owned endpoint |
| Create | `POST /api/minutes/forms/action` requires title and owner, accepts an optional meeting UUID, due date, priority (default `medium`) and notes; a non-empty invalid meeting id returns `400`, and a matching submission (branch, title, owner and meeting) within two minutes returns the existing id with `duplicate: true` |
| Complete | `POST /api/minutes/actions/:id/done` sets one action to `done` only within the caller's branch and returns `404` when the id is unknown or out of branch; the row's Complete button reloads the list |

### Attendance and signatures

| Capability | Description |
|------------|-------------|
| Attendance upsert | `POST /api/minutes/forms/attendance/:id` requires an attendee and defaults status to `confirmed`; it updates the existing row for the same branch, meeting and attendee or inserts one, so confirmation is not duplicated |
| Attendance list | `GET /api/minutes/attendance/:id` lists the meeting's attendance rows in the caller's branch |
| Signature | `POST /api/minutes/forms/sign/:id` requires a signer and a document in the caller's branch, returns `404` for a missing document, and returns the existing signature with `duplicate: true` for a repeated document and signer; a new signature marks the document `signed` unless it is already `approved` |
| Signatures list | `GET /api/minutes/signatures` returns the branch's real signature rows with signer, signed timestamp and document title |

### Request security and sample data

- **CSRF:** `minutes.html` loads the standalone security bootstrap so direct
  navigation exposes `GBSecurity` and `GBSession`. The UI's same-origin
  state-changing requests send `X-CSRF-Token` read from
  `GBSecurity.getCsrfToken()` (falling back to the `csrf_token` cookie) through
  `minutes.js`, `minutes-inline.js` and `minutes-actions.js`. The server's CSRF
  middleware validates the double-submit cookie/header pair on non-exempt
  state-changing methods.
- **Owned endpoints:** The app's document approval and action completion use the
  branch-scoped `/api/minutes/*` handlers. Legacy fragment helper routes under
  `/api/minutes/forms/document/...`, `/api/minutes/forms/template/:name` and
  `/api/minutes/forms/action/:id/done` remain mounted for older callers.
- **Required fields:** Form handlers trim required values and reject blanks with
  `400` (meeting title, action title and owner, document title, signer and
  attendee).
- **Sample seed:** `POST /api/minutes/forms/sample` seeds one deterministic
  fixture for the caller's branch and returns its ids and created count. Rows use
  branch-and-label UUIDv5 ids with `ON CONFLICT DO NOTHING`, so reruns add
  nothing. The fixture contains a meeting, transcript, signed minutes document,
  draft template document, two actions, two attendance rows and one signature.
  Text follows `X-GB-Locale` or the first `Accept-Language` tag normalized to the
  shipped catalogues (English when no header is sent), is localized for the
  supported languages, and involves no outbound calls, secrets or real people.

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/minutes/meetings` | GET | List branch meetings |
| `/api/minutes/forms/meeting` | POST | Schedule a meeting |
| `/api/minutes/forms/meeting/start/:id` | POST | Start or create a meeting as `in_progress` |
| `/api/minutes/forms/meeting/:id` | PATCH | Update meeting title or status |
| `/api/minutes/actions` | GET | List branch action items with ISO due dates |
| `/api/minutes/forms/action` | POST | Create an action item |
| `/api/minutes/actions/:id/done` | POST | Complete an action in the caller's branch |
| `/api/minutes/transcripts` | GET | List Meet and Minutes transcripts for the branch |
| `/api/minutes/forms/transcript` | POST | Add a transcript with language normalization and dedupe |
| `/api/minutes/transcripts/export` | GET | Export branch transcripts as CSV |
| `/api/minutes/signatures` | GET | List branch signature rows |
| `/api/minutes/forms/sign/:id` | POST | Sign a document (deduplicated per signer) |
| `/api/minutes/attendance/:id` | GET | List meeting attendance in the branch |
| `/api/minutes/forms/attendance/:id` | POST | Upsert meeting attendance for one attendee |
| `/api/minutes/documents` | GET | List branch minutes documents with status and version |
| `/api/minutes/forms/document` | POST | Create a minutes document |
| `/api/minutes/documents/:id` | PUT | Update document title or content and bump version |
| `/api/minutes/documents/:id/approve` | POST | Approve a document and bump version |
| `/api/minutes/documents/:id/export` | GET | Export a document as TXT, Markdown, CSV, DOCX or PDF |
| `/api/minutes/forms/sample` | POST | Seed the deterministic branch sample fixture |

---

## Related Pages

- [o365](o365.md) — Calendar integration for meeting sync
