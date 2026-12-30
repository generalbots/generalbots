# Calendar 🟡 PREVIEW - Scheduling

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/calendar-flow.svg" alt="Calendar event flow" width="960" height="524"></div></figure>

> **Your personal scheduling assistant**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/calendar-screen.svg" alt="Calendar Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Calendar creates, edits and deletes events in workspace calendars, shows day,
week and month views, lets you drag and resize events, searches shared free
slots, checks meeting rooms against participants, records guest RSVPs and syncs
with CalDAV clients. Workspace calendars are real records; a fresh workspace
auto-provisions a primary **Default** calendar.

---

## Features

### Views and layout

| View | Description |
|------|-------------|
| **Day** | 24-hour column for the selected day |
| **Week** | Seven-day grid with hourly rows and current-time indicator |
| **Month** | Full month grid with all-day and timed chips |
| **Upcoming** | Sidebar list from the upcoming-events endpoint |

The sidebar also contains the mini calendar and **My Calendars** list. The
sidebar collapses on desktop and becomes a drawer on narrow windows; `Escape`
closes the open drawer.

### Calendars and event form

**Add calendar** loads the calendar-creation form from
`/api/ui/calendar/calendars/new` into a modal, posts JSON
(`name` and chosen colour) to `POST /api/calendar/calendars`, refreshes the
sidebar and reloads events. Failures show "Could not create the calendar."

The event form offers:

| Field | Behaviour |
|-------|-----------|
| **Title** | Required; blank titles are refused with "Add a title" and server `400` |
| **Start / End** | Required; end must be after start (all-day compares civil dates in the browser, and the server requires `end_time > start_time`) |
| **All day** | Stores the civil day at UTC midnight |
| **Location / Description** | Free text |
| **Attendees** | Comma/semicolon/newline-separated e-mails; the form keeps up to 20 valid unique addresses and the server normalises/deduplicates them |
| **Calendar** | Real workspace calendar UUIDs; empty means the workspace default (and the server provisions a Default calendar if none exists) |
| **Reminder** | No reminder, 5 minutes, 15 minutes, 30 minutes, 1 hour or 1 day before |
| **Repeat** | Does not repeat, Daily, Weekly, Monthly or Yearly (`FREQ=DAILY`, `FREQ=WEEKLY`, `FREQ=MONTHLY`, `FREQ=YEARLY`) |

Reminder minutes are stored in the event JSON as
`[{"minutes_before": N, "type": "notification"}]` only for positive values, and
a row is written to `calendar_event_reminders` (replaced on every create or
update; clearing the reminder deletes the rows). The server validates only a
non-empty title and a positive time span; it does not reject past dates.

**Create flow:** **New Event** and clicking a day cell reset the form and clear
any edit id before opening the modal, so a previous edit never turns a creation
into an update. The form validates locally, checks conflicts locally and via
`POST /api/calendar/conflicts`, confirms overlapping bookings, asks about
invitations, then posts `POST /api/calendar/events`.

**Edit/Delete flow:** the event popup's **Edit** pre-fills title, start, end,
all-day, location, description, attendees, calendar, reminder and repeat, then
the submit handler intercepts the form and sends `PUT /api/calendar/events/:id`
with the full payload (calendar, recurrence, all-day and reminder preserved).
**Delete** confirms deletion, asks whether to send cancellation mail, and calls
`DELETE /api/calendar/events/:id` (`?notify=always` when sending).

Every create, edit, drag, resize and keyboard change first opens the narrow
review inspector. It shows the previous and proposed local times in the event's
recorded timezone (plus the viewer's timezone when different), organizer,
participants resolved from the stored event and the number of overlapping
events. Opening or cancelling it performs no write and sends no invitation;
only **Confirm change** continues to the notification choice. Recurring events
also choose **This occurrence only** or **All occurrences in the series**.
`PUT /api/calendar/events/:id` accepts `recurrence_scope: "instance" | "series"`
and, for an instance, `recurrence_original_start`; the server stores an
override row linked through `recurrence_id` and `recurrence_original_start`
(validated so only recurring events can use instance scope). The event also
records its `timezone`; undo is silent and writes the original occurrence and
slot back without sending mail.

### Direct manipulation

| Interaction | Result |
|---|---|
| Click an empty day/week slot | Opens quick-create at the snapped time with a 60-minute default range; `Enter` saves, `Esc` closes |
| Drag vertically over a slot | Same quick-create, prefilled with the dragged range; selection snaps to 15 minutes |
| Drag an event body | Moves the event (across days in week view); releasing saves the new time |
| Drag an event's top or bottom edge | Resizes the event, with a 15-minute minimum |
| Toast **Undo** or `Ctrl`/`Cmd`+`Z` | Restores the previous time after a move/resize (one undo entry; ignored while typing) |
| `Arrow` on a focused event | Moves it by 15 minutes; `Shift`+`Arrow` also shifts one day |
| `Arrow` on a focused all-day event | Moves it by whole days; all-day events cannot be dragged or resized |
| Drag a range or an event | Banner previews the clash with existing events; overlapping chips get a dashed outline |

A moved event is updated optimistically and rolled back if the server refuses
the save. Changes are announced in a polite live region for assistive
technology; event chips are focusable buttons, and on touch devices their hit
area grows to 44 px. The quick-create form has no guest field and posts
`notify: "never"`.

### Conflicts

The drag/move preview scans loaded events locally on every move and posts a
debounced `POST /api/calendar/conflicts` (250 ms) with the primary calendar,
the visible event calendars, start, end and optional `exclude_event_id`.
`calendar_id` is optional on the server; when neither `calendar_id` nor
`calendar_ids` yields an id, the check scans up to 50 calendars in the caller's
workspace ordered by creation time. Explicit ids are de-duplicated, nil ids are
dropped and the list is capped at 50. Cancelled events and events marked free
(transparent) are excluded. The response is `{ has_conflicts, conflicts }`.

The event form checks locally first and then with the server, listing up to
three conflicting titles and offering to save anyway. If the server refuses
the check or returns an incomplete answer, the new event stays in the form.
Check your permissions or connection and choose Save again.

### Finding a shared free slot

**Find a time** opens the free-slot dialog for the period on screen (whole month
for month view, displayed week for week view, selected day for day view):

| Control | Meaning |
|---|---|
| Calendar list | Checkboxes from the caller's calendars (visible calendars checked by default); shared calendars are tagged **Shared** |
| Duration (minutes) | Offered window length, default 30, accepted 1–1440 |
| Earliest / Latest | Daily window in the caller's clock, default 09:00 / 18:00; Latest must be after Earliest |
| Rooms | Resource list loaded from `/api/calendar/resources` when the deployment exposes resources |
| Room turnaround (minutes) | Buffer around the booking, 0–1440, default 0 |

Submitting requires at least one selected calendar and posts to
`POST /api/calendar/free-slots`. The server slices days in the caller's local
offset (clamped to ±14 hours), caps the search window at 31 days, clamps
duration to 1–1440 minutes and buffer to 0–1440 minutes, clamps the daily
window (day start 0–1439, day end at least one minute later up to 1440) and
returns at most `max_slots` windows (UI requests 20; server cap 50). An empty
`calendar_ids` means every calendar in scope; unknown or foreign ids are
ignored. Cancelled events and events with `busy_status = free` do not block
slots; buffers expand busy intervals before merging. The response contains
`free_slots`, `busy` blocks (with shared flags), `searched_calendars`,
`duration_minutes` and `resource_supported`.

Changing calendars, duration, earliest/latest or buffer clears results and asks
you to search again. Choosing a free window opens quick-create at that start
time with the requested duration, but if the deployment has rooms the dialog
first requires choosing a room and checking the room with the participants.
Before quick-create saves, `CalendarFreeSlots.checkDraft` rechecks the draft
against the selected calendars and destination calendar via free-slots; a busy
result or a `409` keeps the draft and status in the popover.

### Checking a room with the participants

When `/api/calendar/resources` returns `supported: true`, the dialog lists
resources with their name, capacity, minimum duration and turnaround. A room is
disabled when it cannot fit the participant count plus the organizer, is
shorter than the requested duration, or needs more turnaround than the buffer.
If resources are absent the dialog shows "Room booking is not available in this
deployment. Times still check participants."; if both calendar and resource
lists fail to load it shows room list unavailable.

A free window is a candidate, not a reservation: the dialog reports the room as
free without booking it. Clicking a window checks the candidate in one
`POST /api/calendar/free-slots` request that carries `resource_id` and the room
plus participant calendar ids, with the buffer extending the queried window. A
conflict keeps the draft (title, agenda, participants, duration, buffer,
timezone) in session storage, lists up to five closest alternatives (same-time
room alternatives first, then nearest free times), and reports unavailable or
unsupported data rather than free. The quick-create form disables save while
busy and sends `resource_id` plus the room name as location.

On save, the server requires the resource to exist in the bot scope (`404`),
resolves the caller to a `users` row (`403` if unresolvable for a new booking),
rejects an overlapping active booking with `409`, inserts a confirmed booking,
and deletes the new event if the booking insert loses a race. Deleting the
event marks its booking cancelled; updating an event updates or creates the
booking after the same conflict check.

### Before invitations are sent

Creating, updating or deleting an event with guests asks first unless the
browser has a remembered choice:

| Action | Question |
|---|---|
| Create | "Send invitations to N guests?" |
| Update | "Send update to N guests?" (asked when guests exist; the server sends only if the change is material) |
| Delete | "Send cancellation to N guests?" |

The choices are **Send**, **Don't send** and **Cancel**; the checkbox "Remember
my choice for this account" stores the choice in browser `localStorage`. No
guests means no prompt. The UI translates **Send** into `notify: "always"` and
**Don't send** into `notify: "never"`; the server treats `always`/`send`/`true`
as sending and any other or absent value as silent. A material change is a
change to title, description, location, start/end, all-day flag, recurrence or
the normalized attendee list. When mail is attempted, the response adds a
`delivery` report with `sent`, `failed`, `guests`, `reason` and `missing` (plus
`event_id`, `method`, `sequence` fields on the notify endpoint result).

Guest RSVPs are stored in `calendar_event_attendees`; the popup lists guests
with Pending / Accepted / Declined / Maybe status and lets a signed-in guest
answer via `POST /api/calendar/events/:id/rsvp`.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | Create new event |
| `T` | Go to today |
| `D` | Day view |
| `W` | Week view |
| `M` | Month view |
| `←` / `→` | Previous / Next period |
| `Esc` | Close the modal, popup, quick-create or free-slot dialog |
| `Ctrl`/`Cmd`+`Z` | Undo the last drag/resize/keyboard time change |
| `Arrow` on a focused event | Move by the 15-minute snap (whole days for all-day events) |
| `Shift`+`Arrow` | Move by one day |

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/calendar/events` | GET | List events; optional `calendar_id`, `start`, `end`, `limit`, `offset`; ordered by start time |
| `/api/calendar/events` | POST | Create event (`title` and positive span required; default calendar when `calendar_id` omitted) |
| `/api/calendar/events/upcoming` | GET | Upcoming events feed |
| `/api/calendar/events/:id` | GET | Get event |
| `/api/calendar/events/:id` | PUT | Update event including all-day, recurrence, reminder, attendees and calendar |
| `/api/calendar/events/:id` | DELETE | Delete event (`?notify=always` sends cancellation and returns `{deleted, id, delivery}`) |
| `/api/calendar/events/:id/rsvp` | POST | Record guest RSVP (`email`, `status`, optional `comment`) |
| `/api/calendar/events/:id/notify` | POST | Re-send the current invitation and return the delivery report |
| `/api/calendar/events/:id/attendees` | GET | Guest RSVP list |
| `/api/calendar/calendars` | GET | List calendars (auto-provisions Default on empty workspace) |
| `/api/calendar/calendars` | POST | Create calendar |
| `/api/calendar/calendars/:id` | GET | Get calendar |
| `/api/calendar/calendars/:id` | PUT | Update calendar |
| `/api/calendar/calendars/:id` | DELETE | Delete calendar |
| `/api/calendar/calendars/:id/share` | POST | Share calendar |
| `/api/calendar/calendars/:id/export` | GET | Export calendar as iCalendar |
| `/api/calendar/calendars/:id/import` | POST | Import iCalendar events |
| `/api/calendar/resources` | GET | List active bot resources (`{supported, resources}`) |
| `/api/calendar/conflicts` | POST | Window overlap check (`calendar_id` optional, optional `calendar_ids`, start/end, `exclude_event_id`) |
| `/api/calendar/free-slots` | POST | Shared free-slot search across selected calendars and optional resource |

### Create Event Request

```json
{
    "title": "Team Meeting",
    "description": "Quarterly planning",
    "start_time": "2026-05-16T14:00:00Z",
    "end_time": "2026-05-16T15:00:00Z",
    "calendar_id": null,
    "attendees": ["sarah@company.com"],
    "location": "Conference Room A",
    "all_day": false,
    "reminder_minutes": 15,
    "recurrence": null,
    "notify": "always",
    "resource_id": null
}
```

`notify` is the organizer's answer to the console prompt: `"always"` sends the
iMIP message after the write; anything else (including a missing field)
performs the write with no mail. The response repeats the event fields and adds
`delivery` (`sent`, `failed`, `guests`, `reason`, `missing`) when a message was
attempted.

### Event Response

```json
{
    "id": "evt-123",
    "calendar_id": "cal-456",
    "title": "Team Meeting",
    "description": "Quarterly planning",
    "location": "Conference Room A",
    "start_time": "2026-05-16T14:00:00Z",
    "end_time": "2026-05-16T15:00:00Z",
    "all_day": false,
    "recurrence": null,
    "reminder_minutes": 15,
    "attendees": ["sarah@company.com"],
    "organizer": "organizer@company.com",
    "sequence": 0,
    "status": "confirmed",
    "color": null,
    "created_at": "2026-05-15T10:30:00Z",
    "updated_at": "2026-05-15T10:30:00Z"
}
```

---

## Syncing with a Calendar Client (CalDAV)

Calendar clients that speak CalDAV (Thunderbird, Apple Calendar, DAVx5 on
Android) can read and write the calendars of a bot:

| Setting | Value |
|---------|-------|
| Server URL | `https://<host>/.well-known/caldav` (redirects to `/caldav`) |
| Username | Your account address (the value is not checked against the token) |
| Password | A General Bots token for your account |
| Authentication | Basic |

Supported operations: discovery (`PROPFIND`), event queries by time range and
by href (`REPORT` with `calendar-query` / `calendar-multiget`), and reading,
writing and deleting individual events (`GET`, `PUT`, `DELETE` on
`/caldav/calendars/<calendar>/<event>.ics`).

Calendar properties such as display name and colour are not editable through
the protocol, so `PROPPATCH` is answered with `403`, which calendar clients
treat as "use the server's value".

---

## Storage and Scope

### Sample workspace

The common Calendar pack includes Sample Calendar, Sample standup, Sample
demo and the weekly GB-COLLAB-CALENDAR-001 event. The weekly event has a
synthetic guest, a 15-minute reminder and four occurrences. The pack also
creates Sample Meeting Room. A room in the list does not imply a booking.

The common pack also adds GB-CALENDAR-TEAM-001 with
a read grant to the synthetic collaborator. GB-CALENDAR-ROOM-001 occupies
Sample Meeting Room from 15 to 45 minutes after the first weekly event
starts. Select both calendars to check the overlap. The Calendar module
plans 13 rows in total.

The branch pack uses deterministic UUIDv5 IDs and sends no invitations.
Use `botserver sampledata preview --branch <uuid>` to inspect planned rows.
Invitations created in the UI are sent
through the normal email/iMIP path, and attendee RSVP state is stored in
`calendar_event_attendees` (`botcalendar/src/invitations.rs`).

Every calendar and event row is written inside a tenant scope. The `calendars`
and `calendar_events` tables each declare three scope columns, and all three are
`NOT NULL` without a default:

| Column | Meaning |
|--------|---------|
| `org_id` | Owning organization |
| `bot_id` | Default bot of the branch |
| `branch_id` | Branch derived from the caller's token |

Requests resolve that scope from the `Authorization` header: the branch comes
from the server-minted token claim, with a fallback to the user-to-organization
binding; the organization is the branch's owning tenant, and the bot is the
branch's default bot. Anonymous callers fall back to the global (nil) scope.

All four writers — the desktop save form, the REST API, `BOOK` / `BOOK MEETING`
and CalDAV — write through that same scope, against a single table definition
held in `botschema`. When a write fails, the caller receives an error rather
than a success message: a booking is only confirmed after the row is stored.
Resource list and resource-existence checks are scoped by the caller's
`bot_id`.

---

## Event links

`app://calendar?event_id=<id>` (and the `gb:deep-link` event with an
`event_id`) opens the event popup, fetching the event when it is outside the
range already loaded. A failed link lookup shows "Could not open that link."

---

## Troubleshooting

### Events Not Syncing

1. Refresh the calendar
2. Check internet connection
3. Verify calendar is enabled in sidebar
4. Wait a few minutes for sync
5. In an external client, confirm the server URL is `/.well-known/caldav` and
   the password is a General Bots token

### Can't Create Events

1. Enter a non-empty title and an end time after the start time
2. Verify the chosen calendar belongs to your workspace
3. For a room booking, verify the resource exists, the caller maps to a user,
   and the room has no overlapping booking (`409`)
4. Check that the start time is before the end time

### Missing Invitations

1. Confirm **Send** rather than **Don't send** was chosen (and check a
   remembered browser preference)
2. Check spam/junk folder in email
3. Verify attendee email addresses are valid
4. Read the `delivery` report for sent and failed counts

---

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Tasks App](./tasks.md) - Task integration
- [Meet App](./meet.md) - Video meetings
- [Calendar API](../../08-rest-api-tools/calendar-api.md) - API reference
