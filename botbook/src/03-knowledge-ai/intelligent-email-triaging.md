# Email Triage and Drafting

The Mail crate exposes LLM-assisted triage and drafting. Triage classifies a
message into four categories; the meeting helper can check a proposed window
and draft a reply. Nothing is auto-accepted or auto-replied.

## Triage

`POST /api/ai/categorize-email` classifies a subject/body as `urgent`,
`meeting_request`, `informational` or `spam`. It calls the model named by
`BOT_EMAIL_LLM_URL` / `BOT_EMAIL_LLM_MODEL`; when no model is configured it
falls back to keyword matching over subject and body
(`botemail/src/handlers/integration.rs`). The same categories exist in the
`EmailCategory` type in `botemail/src/email_triage.rs`.

## Drafting and meetings

| Endpoint | What it does |
|---|---|
| `POST /api/ai/generate-reply` | Returns three short reply suggestions |
| `POST /api/email/refine-draft` | Rewrites a draft from an instruction |
| `POST /api/email/meeting/resolve` | Checks a proposed window against the calendar, returns conflicts and alternative times, and drafts a reply |

`POST /api/calendar/conflicts` is a separate window-overlap check
(`calendar_id`, `start_time`, `end_time`, optional `exclude_event_id`); it does
not parse ICS data. The ICS parser, free-slot search and LLM suggestion in
`botcalendar/src/conflict_resolution.rs` are a library with no mounted route.
There is no `REFINE DRAFT WITH` keyword and no `calendar-work-hours-*`
configuration key. See [Mail](./../07-user-interface/apps/mail.md).
