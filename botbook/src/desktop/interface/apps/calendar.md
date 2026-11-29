# Calendar 🟡 PREVIEW - Scheduling

## What it is

Calendar is the scheduling surface: events, calendars, an upcoming list and iCal import/export.

![Desktop app categories](../../../assets/guides/desktop-map.svg)

<img src="../../../assets/suite/calendar-screen.svg" alt="Calendar month view screen">

<img src="../../../assets/suite/calendar-flow.svg" alt="Calendar event flow">

## Open it

| Task | Where | Label you will see |
|---|---|---|
| Open the app | Desktop launcher | **Calendar** |
| Switch views | View selector | **Day**, **Week**, **Month**, **Year** |
| Move through time | Toolbar | **Today**, **Previous month**, **Next month** |

1. Click **Start**, then **Calendar**.
2. Pick a view and choose a date to place an event.

## Do this

| Task | Control | Label you will see |
|---|---|---|
| Add an event | Header action | **New Event**, **Event title**, **Location**, **Description**, **Attendees** |
| Mark a full-day item | Event form | **All day** |
| Repeat or remind | Event form | **Repeat**, **Reminder** |
| Browse calendars | Sidebar | **My Calendars**, **Personal**, **Add calendar** |
| Read the agenda | Sidebar | **Upcoming**, **Nothing scheduled**, **Schedule an event** |
| Bring in an iCal file | **Import / Export** | **Import iCal File**, **Select .ics file**, **Import to calendar**, **Default Calendar**, **Import**, **Cancel** |
| Invite guests | Event form | **Attendees** — comma-separated addresses; saving the event sends one invitation per guest |
| Track replies | Meeting message in Mail | **Accept**, **Decline** — record the guest's answer on the event's attendee rows |

An invitation is a plain message whose subject is `Meeting: <title>` and whose body carries
`When: <ISO minute>` and the event id. Accept saves the same event in the guest's calendar
and answers the organizer; Decline answers without creating an event. Both answers are
recorded through `POST /api/calendar/events/:id/rsvp`.

## Limits

- The empty states read **No calendars yet** and **No events scheduled**; they are not sync errors.
- If the service cannot load, the app shows **Calendar unavailable**.
- Invitations are sent with the configured email account; without an account the event is saved but no invitation is delivered.
- The upcoming list is capped to 10 events within the next 7 days; use the event list to find later dates.

## Related

- [Suite manual](../suite-manual.md)
- [Tasks](./tasks.md)
- [Meet](./meet.md)
- [Calendar API](../../../dev/api/calendar-api.md)
