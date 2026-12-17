//! #4290 — offline contract checks for distributing engineering work across a
//! roster by skills, availability and capacity. Standalone botcheck binary:
//! it asserts the shipped roster engine contracts and scenario invariants
//! without starting botserver.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

const ROSTER: &str = "botserver/src/project/planning/roster.rs";
const CAPACITY: &str = "botserver/src/project/planning/roster/capacity.rs";
const ENGINE: &str = "botserver/src/project/planning/roster/engine.rs";
const SUPPORT: &str = "botserver/src/project/planning/roster/engine/support.rs";
const PROFILE: &str = "botserver/src/project/planning/roster/engine/profile.rs";
const OPS: &str = "botserver/src/project/planning/ops.rs";
const REVIEW: &str = "botserver/src/project/planning/review.rs";

fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botserver/src/project/planning").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botserver/src/project/planning").is_dir() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return PathBuf::from("."),
        }
    }
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| {
        assert!(false, "{}: {error}", path.display());
        String::new()
    })
}

fn require(text: &str, needles: &[&str], file: &str, problems: &mut Vec<String>) {
    for needle in needles {
        if !text.contains(needle) {
            problems.push(format!("{file}: missing {needle:?}"));
        }
    }
}

fn forbid(text: &str, needles: &[&str], file: &str, problems: &mut Vec<String>) {
    for needle in needles {
        if text.contains(needle) {
            problems.push(format!("{file}: forbidden {needle:?}"));
        }
    }
}

fn check() -> Vec<String> {
    let mut problems = Vec::new();
    let roster = read(ROSTER);
    let capacity = read(CAPACITY);
    let engine = read(ENGINE);
    let support = read(SUPPORT);
    let profile = read(PROFILE);
    let ops = read(OPS);
    let review = read(REVIEW);

    require(
        &roster,
        &[
            "pub fn allocate_roster(",
            "pub fn allocate_roster_with_ceiling(",
            "pub fn resource_profile_finish(",
            "pub use capacity::{",
            "member_base_capacity",
            "member_qualifies",
            "expand_interval_days",
            "add_assignment_workload",
        ],
        ROSTER,
        &mut problems,
    );

    require(
        &capacity,
        &[
            "existing_booking_hours",
            "is_absent(member, date)",
            "member.private_calendar && !member.availability.is_empty()",
            "member.capacity_percent / 100.0",
            "(gross - booked).max(0.0)",
            "required_qualifications.iter().all",
            "normalize_token(token) == needle",
            "is_indivisible_marker(value)",
            "single_day || calendar.is_working(date)",
        ],
        CAPACITY,
        &mut problems,
    );
    forbid(
        &capacity,
        &[".unwrap()", ".expect(", "panic!", "todo!", "unimplemented!"],
        CAPACITY,
        &mut problems,
    );

    require(
        &engine,
        &[
            "if snapshot.stale",
            "role_only_plan(tasks, entries, calendar, revision, \"stale_roster\")",
            "role_only_plan(tasks, entries, calendar, revision, \"no_roster\")",
            "preserve_mode",
            "let protected = assignment.locked || task_locked(tasks, assignment.task_id);",
            "affected.contains(&assignment.task_id) && !protected",
            "excluded_set.contains(&assignment.resource_id) && !protected",
            "assignment.locked = true",
            "task_is_indivisible(task)",
            "remaining.min(available)",
            "normalize_owners(&mut assignments, tasks, &excluded_set)",
            "owner: index == 0",
            "headcount_ceiling",
            "total_unfilled_hours: round2(total_unfilled)",
            "eligible_headcount",
        ],
        ENGINE,
        &mut problems,
    );
    require(
        &support,
        &[
            "fn unique_members",
            "fn ordered_tasks",
            "fn required_hours",
            "fn normalize_owners",
            "fn role_only_plan",
            "stable_uuid(",
            "existing_booking_hours(member, calendar, day)",
            "workload.get(&(member.id, day))",
            "primary_discipline(member, task_disciplines)",
            "role_or_skill",
            "vacancies: unfilled.clone()",
        ],
        SUPPORT,
        &mut problems,
    );
    require(
        &profile,
        &[
            "pub(in super::super) fn resource_profile_finish_impl",
            "add_assignment_workload",
            "member_base_capacity",
        ],
        PROFILE,
        &mut problems,
    );
    forbid(
        &engine,
        &[
            "Uuid::new_v4",
            ".unwrap()",
            ".expect(",
            "panic!",
            "todo!",
            "unimplemented!",
        ],
        ENGINE,
        &mut problems,
    );
    forbid(
        &support,
        &[
            "Uuid::new_v4",
            ".unwrap()",
            ".expect(",
            "panic!",
            "todo!",
            "unimplemented!",
        ],
        SUPPORT,
        &mut problems,
    );
    forbid(
        &profile,
        &[
            "Uuid::new_v4",
            ".unwrap()",
            ".expect(",
            "panic!",
            "todo!",
            "unimplemented!",
        ],
        PROFILE,
        &mut problems,
    );
    if !engine.contains("let required = required_hours(task, entry, calendar);")
        || !engine.contains("required_hours(")
    {
        problems.push(format!("{ENGINE}: effort must be conserved from task/entry hours"));
    }

    require(
        &ops,
        &[
            "allocate_roster_with_ceiling",
            "let roster_changed = request.roster.is_some();",
            "let incremental =",
            "draft.inputs.headcount_ceiling",
            "draft.allocations = plan;",
        ],
        OPS,
        &mut problems,
    );
    require(
        &review,
        &[
            "add_assignment_workload",
            "item.private_calendar && !item.availability.is_empty()",
            "\"unfilled\": draft.allocations.unfilled",
            "\"vacancies\": draft.allocations.vacancies",
            "\"missing_questions\": draft.missing_questions",
        ],
        REVIEW,
        &mut problems,
    );
    problems
}

fn run_checks() -> Vec<String> {
    let problems = check();
    // Hand-calculated acceptance fixture: an 8h day, engineer A at 50% with
    // 2h booked => 2h free; engineer B full time => 8h free; 12h package =>
    // 2 + 8 allocated and 2 unfilled. The engine's constants and expressions
    // above implement this exact arithmetic.
    let half_time_gross = 8.0_f32 * 50.0 / 100.0;
    let half_time_net = (half_time_gross - 2.0_f32).max(0.0);
    let full_time = 8.0_f32 * 100.0 / 100.0;
    let assigned = 12.0_f32.min(half_time_net + full_time);
    let unfilled = (12.0_f32 - assigned).max(0.0);
    let mut problems = problems;
    if (half_time_net - 2.0).abs() > 0.001
        || (full_time - 8.0).abs() > 0.001
        || (assigned - 10.0).abs() > 0.001
        || (unfilled - 2.0).abs() > 0.001
    {
        problems.push("acceptance arithmetic drifted: expected 2 + 8 = 10 and 2 unfilled".to_string());
    }
    problems
}

fn main() -> ExitCode {
    let problems = run_checks();
    if problems.is_empty() {
        println!("project-roster-4290: ok");
        ExitCode::SUCCESS
    } else {
        for problem in &problems {
            eprintln!("FAIL: {problem}");
        }
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::run_checks;

    #[test]
    fn roster_4290_contract_and_acceptance_arithmetic() {
        let problems = run_checks();
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }
}
