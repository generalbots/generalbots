//! Port of `botui/tests/clock_stopwatch_persist.test.js` (#3532/#3572):
//! stopwatch persistence keyed by the session-isolation identity scope.

use crate::apps_ui::batch_03::folder_root::clock_stopwatch_engine::open_clock;
use crate::apps_ui::batch_03::folder_root::isolation::User;
use crate::apps_ui::batch_03::folder_root::util::{read_or_record, shared_storage, storage_get, storage_set, Checks};
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

pub fn run(root: &Path) -> Result<(), String> {
    let mut checks = Checks::new();
    let clock_source = read_or_record(root, "botui/ui/suite/clock/clock-modes.js", &mut checks);
    let isolation_source =
        read_or_record(root, "botui/ui/suite/js/session-isolation.js", &mut checks);

    let a = User::new("u1", "o1");
    let b = User::new("u2", "o1");
    let a_key = "gb-clock-stopwatch:o1|u1";

    // 1. Running stopwatch continues across close/reopen from startedAt.
    {
        let now = Rc::new(Cell::new(1_700_000_000_000i64));
        let local = shared_storage();
        let mut first = open_clock(local.clone(), now.clone(), Some(&a));
        checks.eq(first.display(), "00:00.0", "a fresh stopwatch starts at zero");
        first.start();
        now.set(now.get() + 1600);
        first.tick();
        checks.eq(
            first.display(),
            "00:01.6",
            "the stopwatch paints tenths while running",
        );
        checks.eq(first.button(), "Pause", "the running stopwatch offers Pause");
        first.destroy();
        checks.check(
            storage_get(&local, a_key).is_some(),
            "closing the window persists the stopwatch",
        );
        now.set(now.get() + 4400);
        let reopened = open_clock(local.clone(), now.clone(), Some(&a));
        checks.eq(
            reopened.display(),
            "00:06.0",
            "reopening continues from the start timestamp, not the close value",
        );
        checks.eq(
            reopened.button(),
            "Pause",
            "a running stopwatch restores as running",
        );
        checks.check(
            reopened.intervals_count() == 1,
            "the paint interval is re-armed",
        );
    }

    // 1b. Same-page rebind restores from the durable record.
    {
        let now = Rc::new(Cell::new(1_700_000_000_000i64));
        let local = shared_storage();
        let mut first = open_clock(local.clone(), now.clone(), Some(&a));
        first.start();
        now.set(now.get() + 1600);
        first.tick();
        first.destroy();
        now.set(now.get() + 4400);
        first.rebind();
        checks.eq(
            first.display(),
            "00:06.0",
            "a same-page reopen restores the elapsed value",
        );
        checks.eq(
            first.button(),
            "Pause",
            "a same-page reopen restores the running label",
        );
        checks.check(
            first.intervals_count() == 1,
            "a same-page reopen arms one paint interval",
        );
    }

    // 2. Pause persists accumulated value; reopen stays paused.
    {
        let now = Rc::new(Cell::new(1_700_000_000_000i64));
        let local = shared_storage();
        let mut first = open_clock(local.clone(), now.clone(), Some(&a));
        first.start();
        now.set(now.get() + 2100);
        first.start();
        checks.eq(
            first.display(),
            "00:02.1",
            "pausing keeps the elapsed value",
        );
        checks.eq(first.button(), "Start", "a paused stopwatch offers Start");
        now.set(now.get() + 5000);
        let mut reopened = open_clock(local.clone(), now.clone(), Some(&a));
        checks.eq(
            reopened.display(),
            "00:02.1",
            "a paused stopwatch does not advance while closed",
        );
        checks.eq(
            reopened.button(),
            "Start",
            "a paused stopwatch restores as paused",
        );
        checks.check(
            reopened.intervals_count() == 0,
            "a paused stopwatch arms no paint interval",
        );
        reopened.start();
        now.set(now.get() + 900);
        reopened.tick();
        checks.eq(
            reopened.display(),
            "00:03.0",
            "resuming adds to the accumulated value",
        );
    }

    // 3. Reset clears the durable record.
    {
        let now = Rc::new(Cell::new(1_700_000_000_000i64));
        let local = shared_storage();
        let mut first = open_clock(local.clone(), now.clone(), Some(&a));
        first.start();
        now.set(now.get() + 1500);
        first.tick();
        first.reset();
        checks.eq(
            first.display(),
            "00:00.0",
            "reset clears the visible elapsed value",
        );
        checks.check(
            storage_get(&local, a_key).is_none(),
            "reset removes the persisted record",
        );
        now.set(now.get() + 4000);
        let reopened = open_clock(local.clone(), now.clone(), Some(&a));
        checks.eq(
            reopened.display(),
            "00:00.0",
            "reset survives close/reopen",
        );
        checks.eq(
            reopened.button(),
            "Start",
            "reset restores the Start label",
        );
    }

    // 4. Per-identity scope: switching purges A's record, leftover never read.
    {
        let now = Rc::new(Cell::new(1_700_000_000_000i64));
        let local = shared_storage();
        let mut first = open_clock(local.clone(), now.clone(), Some(&a));
        first.start();
        now.set(now.get() + 1800);
        first.tick();
        first.destroy();

        let second = open_clock(local.clone(), now.clone(), Some(&b));
        checks.eq(
            second.display(),
            "00:00.0",
            "identity B does not inherit identity A's stopwatch",
        );
        checks.check(
            storage_get(&local, a_key).is_none(),
            "the identity switch purges the previous user's stopwatch record",
        );
        checks.check(
            second.intervals_count() == 0,
            "no interval is armed for the new identity",
        );

        let started_at = now.get() - 5000;
        let leftover = format!(
            "{{\"running\":true,\"startedAt\":{started_at},\"accumulated\":0,\"s\":\"o1|u1\"}}"
        );
        storage_set(&local, a_key, &leftover);
        let third = open_clock(local.clone(), now.clone(), Some(&b));
        checks.eq(
            third.display(),
            "00:00.0",
            "a record scoped to another identity is never restored",
        );
        checks.check(
            storage_get(&local, a_key).is_some(),
            "the scoped lookup, not deletion alone, protects the record",
        );
    }

    // 5. A stale writer from identity A cannot recreate B's key after switch.
    {
        let now = Rc::new(Cell::new(1_700_000_000_000i64));
        let local = shared_storage();
        let mut tab_a = open_clock(local.clone(), now.clone(), Some(&a));
        tab_a.start();
        now.set(now.get() + 1200);
        tab_a.tick();

        let tab_b = open_clock(local.clone(), now.clone(), Some(&b));
        checks.eq(tab_b.display(), "00:00.0", "identity B starts clean");
        tab_a.destroy();
        checks.check(
            storage_get(&local, "gb-clock-stopwatch:o1|u2").is_none(),
            "the stale identity A writer cannot create a record for B",
        );
        let reopened = open_clock(local.clone(), now.clone(), Some(&b));
        checks.eq(
            reopened.display(),
            "00:00.0",
            "a late write from the old identity is not inherited",
        );
    }

    // Static wiring assertions.
    checks.check(
        clock_source.contains("STOPWATCH_KEY"),
        "clock-modes owns the stopwatch storage key",
    );
    checks.check(
        clock_source.contains("startedAt"),
        "clock-modes persists a start timestamp",
    );
    checks.check(
        clock_source.contains("stopwatchScope"),
        "clock-modes scopes the record to the current identity",
    );
    checks.check(
        isolation_source.contains("\"gb-clock-stopwatch:\""),
        "session-isolation lists the stopwatch prefix",
    );

    checks.finish("clock_stopwatch_persist")
}

#[cfg(test)]
mod tests {
    #[test]
    fn clock_stopwatch_persist_ports_all_assertions() -> Result<(), String> {
        let root = crate::apps_ui::batch_03::folder_root::util::find_root();
        super::run(&root)
    }

    #[test]
    fn format_stopwatch_tenths_and_minutes() {
        use crate::apps_ui::batch_03::folder_root::clock_stopwatch_engine::format_stopwatch;
        assert_eq!(format_stopwatch(0.0), "00:00.0");
        assert_eq!(format_stopwatch(1600.0), "00:01.6");
        assert_eq!(format_stopwatch(6000.0), "00:06.0");
        assert_eq!(format_stopwatch(61_250.0), "01:01.2");
    }
}
