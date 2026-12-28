//! Regression contract for the Time Clock MVP fixture and sample boot wiring.

use super::common::read_repo;

#[test]
fn issue_4782_fixture_contains_two_users_and_workday_states() -> Result<(), String> {
    let plan = read_repo("botserver/crates/bottimeclock/src/fixture/plan.rs")?;
    for phrase in [
        "Sample Employee One",
        "Sample Employee Two",
        "today-e1-in-1",
        "today-e2-break-start",
        "overtime-pending",
        "overtime-approved",
        "hr_schedules",
        "hr_overtime_rules",
    ] {
        assert!(plan.contains(phrase), "fixture contains {phrase}");
    }
    Ok(())
}

#[test]
fn issue_4782_fixture_is_called_by_sample_boot() -> Result<(), String> {
    let cargo = read_repo("botserver/crates/botsampledata/Cargo.toml")?;
    assert!(cargo.contains("bottimeclock = { workspace = true }"));
    let module = read_repo("botserver/crates/botsampledata/src/seed_all_apps/mod.rs")?;
    assert!(module.contains("mod seed_timeclock;"));
    let domain = read_repo("botserver/crates/botsampledata/src/seed_all_apps/count.rs")?;
    assert!(domain.contains("(\"timeclock\", seed_timeclock)"));
    let seed = read_repo("botserver/crates/botsampledata/src/seed_all_apps/seed_timeclock.rs")?;
    assert!(seed.contains("bottimeclock::seed_timeclock_fixture"));
    Ok(())
}

#[test]
fn issue_4782_ui_keeps_employee_selection_and_dashboard_state() -> Result<(), String> {
    let app = read_repo("botui/ui/suite/timeclock/timeclock.js")?;
    assert!(app.contains("select.value = hasCurrent ? current : select.options[1].value"));
    assert!(app.contains("data-timeclock-employee"));
    let book = read_repo("botbook/src/07-user-interface/apps/timeclock.md")?;
    for phrase in [
        "clock-in/out/break transitions",
        "overtime request/approval",
        "Lightpanda UAT environment",
    ] {
        assert!(book.contains(phrase), "BotBook documents {phrase}");
    }
    Ok(())
}
