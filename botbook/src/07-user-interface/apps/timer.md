# Timer 🟢 GA


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/timer-screen.svg" alt="Timer Interface Screen" width="960" height="600"></div></figure>

Timer is a countdown and focus timer that lives in the suite, so a session timer does not have to live on another device.

## What it does

| Capability | Detail |
|---|---|
| **Countdown** | Set a duration and run it down |
| **Focus sessions** | Built for work intervals rather than one-off alarms |
| **Clear phase handoff** | A finished countdown shows the next phase ready to start, including after the window slept or was reopened |
| **Desktop presence** | Runs as a window in the desktop shell, alongside the work it times |

## Choosing between the time apps

The suite has three time-related surfaces, and they are not interchangeable:

| App | Purpose |
|---|---|
| **Timer** | A countdown for the next N minutes |
| [Time Clock](./timeclock.md) | Attendance and worked hours, with overtime records |
| [Clock](clock.md) | Always-on current time on the desktop |

Use Timer for attention, Time Clock for the record, and the Clock widget for orientation.

## Opening it

Timer is a **supported** application. Open **Timer** from the app menu.

## Try a one-minute countdown

1. Sign in and open **Timer** from the desktop. A fresh profile starts at **25:00**. Under **Saved focus routines**, select **Quick test** (01:00).
2. Select **Start**, then **Pause**. Close and reopen Timer. Confirm the remaining time and select **Resume**. You can work in another desktop window while the timer runs.
3. At zero, **Short Break** is ready at **05:00**. Select **Start** when ready. If Timer was closed at the deadline, opening it shows the handoff. Reloading keeps the completed session count.

Focus (25 minutes), Short Break (5 minutes) and Quick test (1 minute) appear once per signed-in profile. Deleting a saved routine keeps it off the list. To add your own, use whole minutes and seconds, enter a name and select **Save routine**. Use a duration of at least one second.

## Storage and notifications

The browser keeps routines, countdown state and the Chat preference on this device for the current workspace, branch and account. Standalone data saved without an identity stays separate. Clearing site data removes saved progress. When storage is blocked, the countdown still runs in the open window, but reopening cannot restore new progress.

Chat notifications are off by default. Browser notifications depend on browser permissions and desktop settings. If notifications are blocked, check the next phase inside Timer.

## See Also

- [Clock](./clock.md) - Desktop clock and widget
- [Time Clock](./timeclock.md) - Attendance and hours
- [Apps overview](./) - Stability classification for the whole suite
