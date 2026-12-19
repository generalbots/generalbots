use crate::business::batch_32::batch_common::common::{ensure, locale_text, read_suite, LOCALES};
use crate::business::batch_32::batch_common::timer_model::TimerEnv;
use serde_json::{json, Value};

const NEW_KEYS: [&str; 3] = [
    "timer-transition-complete",
    "timer-transition-away",
    "timer-ready-hint",
];

fn nested_i64(state: &Value, outer: &str, inner: &str) -> Option<i64> {
    state
        .get(outer)
        .and_then(|value| value.get(inner))
        .and_then(Value::as_i64)
}

pub fn issue_3547_normal_completion() -> Result<(), String> {
    let clock = 1_700_000_000_000_i64;
    let mut normal = TimerEnv::new(clock, None);
    ensure(normal.set_mode(25), "setMode(25) succeeds")?;
    normal.start();
    normal.advance(25 * 60 * 1000);
    normal.run_interval(0);
    ensure(
        normal.text("timerDisplay") == "05:00",
        "the break is armed at 05:00",
    )?;
    ensure(
        normal.text("timerLabel") == "Short Break",
        "the break label is shown",
    )?;
    ensure(
        normal.text("timerPhase").starts_with("Focus complete"),
        "the phase announces the completed focus interval",
    )?;
    ensure(
        normal.text("timerPhase").contains("Short Break"),
        "the phase names the ready break",
    )?;
    ensure(
        normal.text("timerSessions") == "1 session completed",
        "the completed focus interval is counted once",
    )?;
    ensure(
        !normal.hidden("timerStart"),
        "Start is offered for the break",
    )?;
    ensure(
        normal.hidden("timerPause"),
        "nothing is running yet",
    )?;
    ensure(
        normal.toasts
            .first()
            .map(|text| text.contains("Short Break"))
            .unwrap_or(false),
        "the toast names the ready phase",
    )?;
    ensure(
        normal
            .notifications
            .first()
            .map(|text| text.contains("Short Break"))
            .unwrap_or(false),
        "the desktop notification names the ready phase",
    )?;
    let state = normal.state()?;
    ensure(
        state.get("modeMin").and_then(Value::as_i64) == Some(5),
        "the next mode is persisted",
    )?;
    ensure(
        nested_i64(&state, "transition", "fromMin") == Some(25),
        "the transition keeps the finished mode",
    )?;
    ensure(
        nested_i64(&state, "transition", "toMin") == Some(5),
        "the transition keeps the ready mode",
    )?;
    Ok(())
}

pub fn issue_3547_sleep_completion() -> Result<(), String> {
    let clock = 1_700_000_000_000_i64;
    let mut slept = TimerEnv::new(
        clock,
        Some(json!({
            "totalSeconds": 1500,
            "remaining": 900,
            "running": true,
            "endsAt": clock - 5000,
            "sessions": 2,
            "modeMin": 25,
        })),
    );
    ensure(
        slept.text("timerPhase").contains("while you were away"),
        "a deadline crossed in sleep is described as away",
    )?;
    ensure(
        slept.text("timerPhase").contains("Short Break"),
        "the sleeping completion names the ready break",
    )?;
    ensure(
        slept.text("timerSessions") == "3 sessions completed",
        "the sleeping completion is counted exactly once",
    )?;
    ensure(
        slept.text("timerDisplay") == "05:00",
        "the break is armed",
    )?;
    let state = slept.state()?;
    ensure(
        state
            .get("transition")
            .and_then(|value| value.get("away"))
            .and_then(Value::as_bool)
            == Some(true),
        "the away flag is persisted",
    )?;
    slept.visibility_change();
    ensure(
        slept.state()?.get("sessions").and_then(Value::as_i64) == Some(3),
        "returning to the tab does not double count",
    )?;
    Ok(())
}

pub fn issue_3547_reopen_and_legacy_zero() -> Result<(), String> {
    let clock = 1_700_000_000_000_i64;
    let reopened = TimerEnv::new(
        clock,
        Some(json!({
            "totalSeconds": 300,
            "remaining": 300,
            "running": false,
            "endsAt": null,
            "sessions": 3,
            "modeMin": 5,
            "transition": {
                "fromMin": 25,
                "toMin": 5,
                "at": clock - 30000,
                "away": false,
            },
        })),
    );
    ensure(
        reopened.text("timerPhase").starts_with("Focus complete"),
        "the completed transition survives a reopen",
    )?;
    ensure(
        reopened.text("timerSessions") == "3 sessions completed",
        "reopening does not add a session",
    )?;
    ensure(
        reopened.text("timerDisplay") == "05:00",
        "the break stays armed",
    )?;

    let legacy = TimerEnv::new(
        clock,
        Some(json!({
            "totalSeconds": 1500,
            "remaining": 0,
            "running": false,
            "endsAt": null,
            "sessions": 4,
            "modeMin": 25,
        })),
    );
    ensure(
        legacy.text("timerPhase").starts_with("Focus complete"),
        "a legacy zero names the finished focus interval",
    )?;
    ensure(
        legacy.text("timerLabel") == "Short Break",
        "a legacy zero arms the break instead of keeping focus",
    )?;
    ensure(
        legacy.text("timerSessions") == "4 sessions completed",
        "a legacy zero does not invent a new session",
    )?;
    ensure(
        legacy.text("timerDisplay") == "05:00",
        "the legacy zero shows the break",
    )?;
    Ok(())
}

pub fn issue_3547_start_and_break_completion() -> Result<(), String> {
    let clock = 1_700_000_000_000_i64;
    let mut legacy = TimerEnv::new(
        clock,
        Some(json!({
            "totalSeconds": 1500,
            "remaining": 0,
            "running": false,
            "endsAt": null,
            "sessions": 4,
            "modeMin": 25,
        })),
    );
    legacy.start();
    ensure(
        legacy.text("timerPhase") == "Active phase: Short Break",
        "starting the break replaces the transition notice",
    )?;
    ensure(
        legacy.state()?.get("transition").map(Value::is_null) == Some(true),
        "starting clears the stored transition",
    )?;
    legacy.advance(5 * 60 * 1000);
    legacy.run_interval(0);
    ensure(
        legacy.text("timerPhase").starts_with("Short Break complete"),
        "the break completion is announced",
    )?;
    ensure(
        legacy.text("timerPhase").contains("Long Break"),
        "the break completion arms the long break",
    )?;
    ensure(
        legacy.state()?.get("sessions").and_then(Value::as_i64) == Some(5),
        "the break completion is counted",
    )?;
    Ok(())
}

pub fn issue_3547_destroy_and_locale_keys() -> Result<(), String> {
    let clock = 1_700_000_000_000_i64;
    let timer_source = read_suite("timer/timer.js")?;
    for needle in [
        "function enterReady",
        "function completePhase",
        "function readTransition",
        "timer-transition-away",
    ] {
        ensure(
            timer_source.contains(needle),
            format!("timer.js carries {needle}"),
        )?;
    }
    let mut closed = TimerEnv::new(clock, None);
    closed.start();
    closed.destroy();
    ensure(
        closed.state()?.get("running").and_then(Value::as_bool) == Some(true),
        "destroy persists the running deadline",
    )?;
    ensure(
        closed.intervals.first().map(|active| !*active).unwrap_or(false),
        "destroy stops the interval",
    )?;
    for locale in LOCALES {
        let catalog = locale_text(locale, "apps.ftl")?;
        for key in NEW_KEYS {
            ensure(
                catalog.contains(&format!("\n{key} =")),
                format!("{locale} is missing {key}"),
            )?;
        }
        ensure(
            catalog.contains("timer-transition-complete = {from}"),
            format!("{locale} keeps {{from}}"),
        )?;
        ensure(
            catalog.contains("timer-transition-away = {from}"),
            format!("{locale} keeps the away source"),
        )?;
        ensure(catalog.contains("{to}"), format!("{locale} keeps {{to}}"))?;
    }
    Ok(())
}
