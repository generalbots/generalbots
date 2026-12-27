# Clock

Clock is the single time surface of the suite: a regular app with Time,
Stopwatch and Timer tabs, and the desktop clock widget. There is no separate
duplicate clock widget entry — removed in #3424; the registry has one `clock`
app, and a stored widget layout that referenced `/suite/widgets/clock.html`
migrates to `/suite/clock/clock.html?widget=1`.

## What it does

| Tab | Detail |
|---|---|
| **Time** | Live time, date, the shown zone's offset and its distance from the reader's zone (`GMT+9 · … vs local`); pick any IANA timezone. The choice is saved in `localStorage` under `gb-timezone` and restored on reopen; a valid `?timezone=` launch parameter is also saved. The compare section can pin zones, scrub a shared time cursor and exact time, show a day/hour strip and a 09:00–17:00 working-hours band, and produce a reviewed calendar draft without sending invitations. |
| **Stopwatch** | Start/Pause, Lap (disabled while paused), Reset and a lap list (newest first, showing each split). The running state, accumulated time and laps survive closing and reopening the window, keyed to the signed-in identity scope (`gb-clock-stopwatch:<scope>`); a running stopwatch keeps counting while closed because the record stores its segment start timestamp. Reset clears the stored record. |
| **Timer** | Countdown with whole-number minute (0–999) and second (0–59) inputs, a progress track and Start/Pause/Reset. Zero or non-positive durations and invalid ranges are refused with an inline alert; completion pauses and beeps three times. Timer state is not persisted across reopen. |

The Time view also has **Time zone help** (opens Chat with the active mode
label, or reports that Chat is unavailable) and **Find a good meeting time**
(opens a Chat handoff with the pinned zones and shared time; it asks you to pin
a zone first if none is pinned). Opening Calendar from the draft opens Calendar
without sending invitations.

## The desktop widget

The widget renders the same implementation at `/suite/clock/clock.html?widget=1`:
time and date only, no tabs, no compare section. The compact view is also
detected when the partial is injected under a `.gb-widget` / `.gb-widget-body`
host. It paints once even while the document is hidden so a background or
injected widget never shows the placeholder, ticks every second and pauses
while the tab is hidden. Add it from the desktop context menu (system widgets)
or the launcher's *Add as widget* action.

## Deep links and fixture

`app://clock` (optionally `?timezone=UTC`) opens Clock; launch parameters are
read from the page query and the host window's parameters. The optional
`?fixture=1` parameter seeds the deterministic `localStorage` fixture once:
`gb-timezone` becomes `America/New_York` and the current identity scope gets a
paused stopwatch at 12 seconds with two laps (5 s and 7 s). Existing keys are
kept and reruns never duplicate laps.

## Related

- [Timer](./timer.md)
- [Timeclock](./timeclock.md)
