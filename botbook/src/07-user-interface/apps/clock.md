# Clock

Clock is the single time surface of the suite: a regular app with Time,
Stopwatch and Timer tabs, and the desktop clock widget. There is no separate
duplicate clock widget entry — removed in #3424, and a stored
layout that referenced it migrates to `clock`.

## What it does

| Tab | Detail |
|---|---|
| **Time** | Live local time, date, the shown zone's offset and its distance from the reader's zone; pick any IANA timezone. |
| **Stopwatch** | Start, lap and reset with a lap list. Elapsed time and the running state survive closing and reopening the window, scoped to the signed-in identity. |
| **Timer** | Countdown with minute/second inputs and a progress track. |

## The desktop widget

The widget renders the same implementation at `/suite/clock/clock.html?widget=1`:
time and date only, no tabs, ticking every second and pausing while the tab is
hidden. Add it from the desktop context menu (widgets) or the launcher tile's
*Add as widget* action.

## Deep links

`app://clock` opens Clock. When the Clock page receives a
`?timezone=UTC` query, it selects UTC; other valid IANA names and aliases are
also supported. UTC is always offered, even when the browser's timezone
enumeration omits it. An invalid query falls back to the local zone (or UTC if
the local zone is unavailable). Switching the displayed timezone is still
client-local; this does not establish persisted preferences or server sync.
The old clock widget deep link resolves to Clock through the launcher alias map.

## Related

- [Timer](./timer.md)
- [Timeclock](./timeclock.md)
