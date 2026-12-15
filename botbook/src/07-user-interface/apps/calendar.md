# Calendar 🟡 PREVIEW - Scheduling

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/calendar-flow.svg" alt="Calendar event flow" width="960" height="524"></div></figure>

> **Your personal scheduling assistant**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/calendar-screen.svg" alt="Calendar Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Calendar is your scheduling hub in General Bots Suite. Create events, manage appointments, schedule meetings, and let the AI help you find the perfect time. Calendar syncs with your other apps so you never miss an important date.

---

## Features

### Views

| View | Description |
|------|-------------|
| **Day** | Hourly breakdown of single day |
| **Week** | 7-day overview |
| **Month** | Full month grid |
| **Agenda** | List of upcoming events |

### Direct manipulation

| Interaction | Result |
|---|---|
| Click an empty day/week slot | Quick-create at that time (title, start, end); `Enter` saves, `Esc` closes |
| Drag vertically over a slot | Same quick-create, prefilled with the dragged range; the selection snaps to 15 minutes |
| Drag an event body | Moves the event (across days in week view); releasing saves the new time |
| Drag an event's top or bottom edge | Resizes the event |
| Toast **Undo** or `Ctrl`/`Cmd`+`Z` | Restores the previous time after a move/resize |
| `Arrow` on a focused event | Moves it by the 15-minute snap |
| `Alt`+`Arrow` | Resizes the event |
| `Shift`+`Arrow` | Moves it by one day |
| Drag a range or an event | The banner previews the clash with existing events, and overlapping chips get a dashed outline |

A moved event is updated optimistically and rolled back if the server refuses
the save. Changes are announced in a polite live region for assistive
technology, and event chips are focusable buttons; on touch devices their hit
area grows to 44 px.

### Finding a shared free slot

**Find a time** in the sidebar searches the period on screen (day, week or month)
for windows where every selected calendar is free:

| Control | Meaning |
|---|---|
| Calendar list | Which calendars must be free; shared calendars are tagged |
| Duration | Minimum length of the offered window, in minutes |
| Earliest / Latest | Daily working window, in the caller's clock |
| Rooms | Resource calendars the booking may use; a room must fit the people and the turnaround |
| Room turnaround (minutes) | Buffer the room needs before or after the booking |

The result lists the free windows; choosing one opens the quick-create popover
at that start time with the requested duration. Changing the calendars,
duration or working hours clears the results so you can search again. Calendar
checks the draft time against the selected calendars and the destination
calendar before saving. If that time has become busy, change the time in the
same draft and save again. The search posts to
`/api/calendar/free-slots`, which reads the caller's calendars and excludes
cancelled events and those marked free (transparent).

### Checking a room with the participants

When the deployment exposes resource calendars, the dialog also lists **Rooms**.
A room is a calendar with a stable identifier, a capacity and a turnaround.
Selecting one checks the room in the same `/api/calendar/free-slots` request as
the participant calendars, so one answer covers both. Rooms that are too small,
shorter than the requested duration or unable to meet the turnaround are
excluded before the search.

A free window is a candidate, not a reservation: the dialog reports the room as
free without claiming it. The quick-create save keeps the room identifier and
rechecks the room before writing the event. If the room has been taken, the
draft — title, agenda, participants, duration and buffer — stays in the dialog
and the closest free rooms or windows are listed as alternatives. A failed or
partial lookup is shown as unavailable data, never as free, and a repeated
confirmation for the same room, time and participants creates one reservation.
A deployment without resource calendars labels the room area as unsupported and
continues to check participants only.

### Before invitations are sent

Creating, updating or deleting an event with guests asks first:

| Action | Question |
|---|---|
| Create | "Send invitations to N guests?" |
| Update | "Send update to N guests?" — only when something material changed |
| Delete | "Send cancellation to N guests?" |

The choices are **Send**, **Don't send** and **Cancel**; the account can
remember the answer. No guests means no prompt. The server sends only when the
request says `notify: "always"`, so an API client that omits the field performs
the change with zero e-mail. When a message is sent, the response carries a
`delivery` report with the sent and failed counts.

### Calendars

| Calendar | Icon | Use For |
|----------|------|---------|
| Personal | 🟢 | Private appointments |
| Work | 🔵 | Professional meetings |
| Team | 🟣 | Shared team events |
| Holidays | 🔴 | Public holidays |

### Event Types

| Type | Icon | Description |
|------|------|-------------|
| Meeting | 👥 | Group meetings |
| Call | 📞 | Phone/video calls |
| Reminder | 🔔 | Personal reminders |
| All-Day | 📅 | Full day events |
| Recurring | 🔄 | Repeating events |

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
| `Enter` | Open event details |
| `Esc` | Close the modal, popup or quick-create |
| `Ctrl`/`Cmd`+`Z` | Undo the last drag/resize |
| `Arrow` on a focused event | Move by the 15-minute snap |
| `Alt`+`Arrow` | Resize the event |
| `Shift`+`Arrow` | Move by one day |

---

## Scheduling via Chat

### Creating an Event

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Schedule a meeting with Sarah tomorrow at 2pm</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Meeting scheduled!</p>
      <p>👥 Meeting with Sarah</p>
      <p>📅 Tomorrow at 2:00 PM</p>
      <p>⏱️ Duration: 1 hour</p>
      <p>Invitation sent to Sarah.</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

### Checking Your Schedule

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>What's on my calendar today?</p>
      <div class="wa-time">08:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📅 Today's Schedule (May 15):</p>
      <p>09:00 AM - Team Standup (30 min)</p>
      <p>11:00 AM - Client Call (1 hour)</p>
      <p>02:00 PM - Project Review (1 hour)</p>
      <p>04:30 PM - 1:1 with Manager (30 min)</p>
      <p>You have 4 events today.</p>
      <div class="wa-time">08:00</div>
    </div>
  </div>
</div>

### Finding Available Time

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>When am I free this week for a 2-hour meeting?</p>
      <div class="wa-time">09:15</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🗓️ Available 2-hour slots this week:</p>
      <p>• Tuesday 3:00 PM - 5:00 PM</p>
      <p>• Wednesday 10:00 AM - 12:00 PM</p>
      <p>• Thursday 2:00 PM - 4:00 PM</p>
      <p>• Friday 9:00 AM - 11:00 AM</p>
      <p>Would you like to book one of these?</p>
      <div class="wa-time">09:15</div>
    </div>
  </div>
</div>

### Rescheduling Events

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Move my 2pm meeting to 4pm</p>
      <div class="wa-time">13:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Meeting rescheduled!</p>
      <p>👥 Project Review</p>
      <p>📅 Today at 4:00 PM (was 2:00 PM)</p>
      <p>Updated invitations sent to attendees.</p>
      <div class="wa-time">13:30</div>
    </div>
  </div>
</div>

### Setting Reminders

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Remind me about the dentist appointment on Friday at 9am</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Reminder set!</p>
      <p>🔔 Dentist appointment</p>
      <p>📅 Friday at 9:00 AM</p>
      <p>⏰ I'll remind you 1 hour before.</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
</div>

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/calendar/events` | GET | List events |
| `/api/calendar/events` | POST | Create event |
| `/api/calendar/events/:id` | GET | Get event details |
| `/api/calendar/events/:id` | PUT | Update event |
| `/api/calendar/events/:id` | DELETE | Delete event (`?notify=always` sends the cancellation) |
| `/api/calendar/conflicts` | POST | Window overlap check (`calendar_id`, optional `calendar_ids`, start/end) |
| `/api/calendar/free-slots` | POST | Shared free-slot search across the selected calendars |

### Query Parameters

| Parameter | Values | Default |
|-----------|--------|---------|
| `start` | ISO date | Today |
| `end` | ISO date | +30 days |
| `calendar` | Calendar name | All |
| `view` | `day`, `week`, `month` | `month` |

### Create Event Request

```json
{
    "title": "Team Meeting",
    "start_time": "2025-05-16T14:00:00Z",
    "end_time": "2025-05-16T15:00:00Z",
    "calendar_id": null,
    "attendees": ["sarah@company.com"],
    "location": "Conference Room A",
    "reminder_minutes": 15,
    "recurrence": null,
    "notify": "always"
}
```

`notify` is the organizer's answer to the console prompt: `"always"` sends the
iMIP message after the write, anything else (including a missing field) performs
the write with no mail. The response repeats the event fields and adds
`delivery` (`sent`, `failed`, `guests`, `reason`, `missing`) when a message was
attempted.

### Event Response

```json
{
    "id": "evt-123",
    "title": "Team Meeting",
    "start": "2025-05-16T14:00:00Z",
    "end": "2025-05-16T15:00:00Z",
    "calendar": "work",
    "attendees": [
        {
            "email": "sarah@company.com",
            "status": "accepted"
        }
    ],
    "location": "Conference Room A",
    "reminder": 15,
    "created": "2025-05-15T10:30:00Z"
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

---

## Integration with Tasks

Tasks with due dates automatically appear on your calendar. When you complete a task, it's marked as done on the calendar too.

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

1. Verify you have write access to the calendar
2. Check that start time is before end time
3. Ensure date is not in the past

### Missing Invitations

1. Check spam/junk folder in email
2. Verify attendee email addresses
3. Check notification settings

---

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Tasks App](./tasks.md) - Task integration
- [Meet App](./meet.md) - Video meetings
- [Calendar API](../../08-rest-api-tools/calendar-api.md) - API reference