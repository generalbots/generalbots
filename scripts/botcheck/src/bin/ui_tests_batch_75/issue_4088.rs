use crate::issue_4088_contract::check_contracts;
use crate::project_calendar::Calendar;
use crate::project_preview::{is_stale, preview_move};
use crate::project_schedule::{Assignment, Dependency, Task};
use crate::project_simulation::{contributors, day_capacity, simulate};
use crate::project_types::{Model, Preview};
use crate::project_fixture::{
    day_of, fixture, move_request, options_for, review_preview, row_on, Fixture, MONDAY,
    NEXT_MONDAY, TUESDAY,
};
use crate::support::Checks;
use std::collections::HashSet;

fn check_fixture_shapes(fx: &Fixture, checks: &mut Checks) -> Model {
    let model = simulate(&fx.tasks, &fx.resources, &fx.assignments, &options_for(fx));
    match row_on(&model, MONDAY) {
        Some(row) => {
            checks.check(row.allocated == 6.0, "Monday allocated is 6h");
            checks.check(row.capacity == 4.0, "Monday capacity is 4h");
            checks.check(row.overload == 2.0, "Monday overload is 2h");
            checks.check(row.remaining == 0.0, "Monday remaining is 0");
            let mut ids: Vec<String> = row.tasks.iter().map(|task| task.id.clone()).collect();
            ids.sort();
            let mut wanted = vec![fx.design.clone(), fx.review.clone()];
            wanted.sort();
            checks.check(ids == wanted, "Monday tasks are Design and Review");
            checks.check(model.overload_days == 1, "one overloaded day");
            checks.check(model.sums.overload == 2.0, "model overload sum is 2h");
        }
        None => checks.check(false, "missing Monday row"),
    }

    let calendar = Calendar::new(Some(&fx.working_days), &[]);
    let empty_unavailable: HashSet<i64> = HashSet::new();
    checks.check(
        day_capacity(&calendar, &fx.resources[0], day_of(MONDAY), &empty_unavailable, 8.0)
            == 4.0,
        "50% of an 8-hour day is four hours",
    );

    let list = contributors(&model);
    let mut names: Vec<String> = list.iter().map(|item| item.task_name.clone()).collect();
    names.sort();
    checks.check(
        names == vec!["Design".to_string(), "Review".to_string()],
        "contributors identify both assignments",
    );
    if let Some(first) = list.first() {
        checks.check(first.overload == 2.0, "contributor overload is 2h");
    } else {
        checks.check(false, "contributors are not empty");
    }

    let mut split = fx.assignments.clone();
    if let Some(first) = fx.assignments.first() {
        split.push(first.clone());
        split.push(first.clone());
    }
    let split_model = simulate(&fx.tasks, &fx.resources, &split, &options_for(fx));
    match row_on(&split_model, MONDAY) {
        Some(row) => {
            checks.check(row.allocated == 6.0, "duplicate rows do not add hours");
            checks.check(row.overload == 2.0, "duplicate rows keep overload 2h");
        }
        None => checks.check(false, "split allocation Monday row exists"),
    }

    let spread = vec![Assignment {
        id: "split".to_string(),
        task_id: fx.review.clone(),
        resource_id: fx.ana.clone(),
        units: 50.0,
        work_hours: 3.0,
        start_date: MONDAY.to_string(),
        end_date: TUESDAY.to_string(),
    }];
    let spread_model = simulate(&fx.tasks, &fx.resources, &spread, &options_for(fx));
    checks.check(
        row_on(&spread_model, MONDAY).map(|row| row.allocated) == Some(1.5),
        "spread effort is divided across Monday",
    );
    checks.check(
        row_on(&spread_model, TUESDAY).map(|row| row.allocated) == Some(1.5),
        "spread effort is divided across Tuesday",
    );

    let mut holiday_opts = options_for(fx);
    holiday_opts.holidays = vec![MONDAY.to_string()];
    let holiday_model = simulate(&fx.tasks, &fx.resources, &fx.assignments, &holiday_opts);
    match row_on(&holiday_model, MONDAY) {
        Some(row) => {
            checks.check(row.capacity == 0.0, "holiday capacity is zero");
            checks.check(row.overload == 6.0, "holiday overload is six hours");
            checks.check(row.reason == "holiday", "holiday reason is reported");
        }
        None => checks.check(false, "holiday Monday row exists"),
    }

    let mut resources = fx.resources.clone();
    resources[0].unavailable = vec![MONDAY.to_string()];
    let off_model = simulate(&fx.tasks, &resources, &fx.assignments, &options_for(fx));
    match row_on(&off_model, MONDAY) {
        Some(row) => {
            checks.check(row.capacity == 0.0, "time off capacity is zero");
            checks.check(row.overload == 6.0, "time off overload is six hours");
            checks.check(row.reason == "time-off", "time off reason is reported");
        }
        None => checks.check(false, "time off Monday row exists"),
    }

    let weekend = vec![Assignment {
        id: "weekend".to_string(),
        task_id: fx.review.clone(),
        resource_id: fx.ana.clone(),
        units: 50.0,
        work_hours: 3.0,
        start_date: "2026-01-10".to_string(),
        end_date: "2026-01-10".to_string(),
    }];
    let weekend_model = simulate(&fx.tasks, &fx.resources, &weekend, &options_for(fx));
    checks.check(weekend_model.rows.len() == 1, "weekend produces one row");
    if let Some(row) = weekend_model.rows.first() {
        checks.check(row.date == "2026-01-10", "weekend row date");
        checks.check(row.capacity == 0.0, "weekend capacity is zero");
        checks.check(row.allocated == 3.0, "weekend allocated is 3h");
        checks.check(row.overload == 3.0, "weekend overload is 3h");
        checks.check(row.reason == "weekend", "weekend reason is reported");
    } else {
        checks.check(false, "weekend row exists");
    }

    let mut unknown_assignments = fx.assignments.clone();
    unknown_assignments.push(Assignment {
        id: "unknown".to_string(),
        task_id: fx.launch.clone(),
        resource_id: fx.ana.clone(),
        units: 0.0,
        work_hours: 0.0,
        start_date: MONDAY.to_string(),
        end_date: MONDAY.to_string(),
    });
    let unknown_model = simulate(&fx.tasks, &fx.resources, &unknown_assignments, &options_for(fx));
    match row_on(&unknown_model, MONDAY) {
        Some(row) => {
            checks.check(row.unknown, "Monday row is unknown");
            checks.check(row.allocated == 6.0, "unknown effort is not counted as zero");
        }
        None => checks.check(false, "unknown Monday row exists"),
    }
    checks.check(
        unknown_model.unknown_tasks == vec![fx.launch.clone()],
        "unknown task list carries Launch",
    );
    model
}

fn check_preview_cases(fx: &Fixture, checks: &mut Checks) -> (Option<Preview>, Option<Preview>) {
    let flexible = review_preview(fx);
    match &flexible {
        Some(result) => {
            checks.check(result.status == "feasible", "flexible move is feasible");
            checks.check(result.feasible, "flexible move feasible flag");
            checks.check(result.load.before.total == 2.0, "before load is 2h");
            checks.check(result.load.after.total == 0.0, "after load is 0h");
            checks.check(result.milestone.before.date == NEXT_MONDAY, "milestone before date");
            checks.check(result.milestone.after.date == NEXT_MONDAY, "milestone after date");
            checks.check(!result.milestone.delayed, "milestone is not delayed");
            checks.check(result.move.from_date == MONDAY, "move starts Monday");
            checks.check(result.move.to_date == TUESDAY, "move lands Tuesday");
            match result.impacted_tasks.iter().find(|task| task.id == fx.review) {
                Some(task) => {
                    checks.check(task.before.early_start == MONDAY, "Review started Monday");
                    checks.check(task.after.early_start == TUESDAY, "Review moves to Tuesday");
                    checks.check(task.before.total_float >= 2, "Review float before is at least 2");
                    checks.check(task.after.total_float >= 1, "Review float after is at least 1");
                }
                None => checks.check(false, "Review is impacted"),
            }
            checks.check(!result.critical_changed, "critical path is unchanged");
        }
        None => checks.check(false, "flexible preview exists"),
    }

    let critical = preview_move(
        &fx.tasks,
        &fx.resources,
        &fx.assignments,
        &options_for(fx),
        &move_request(&fx.design, TUESDAY),
    );
    match &critical {
        Some(result) => {
            checks.check(result.status == "delay", "critical move status is delay");
            checks.check(!result.feasible, "critical move is infeasible");
            checks.check(result.load.after.total == 0.0, "critical move clears overload");
            checks.check(result.milestone.before.date == NEXT_MONDAY, "critical milestone before");
            checks.check(result.milestone.after.date == "2026-01-13", "critical milestone after");
            checks.check(result.milestone.delayed, "critical move delays milestone");
            let ids: Vec<String> = result
                .impacted_tasks
                .iter()
                .map(|task| task.id.clone())
                .collect();
            for wanted in [&fx.design, &fx.build, &fx.launch] {
                checks.check(ids.contains(wanted), "critical impacted task is present");
            }
            checks.check(
                result.violated_dependencies.is_empty(),
                "critical move violates no dependency",
            );
        }
        None => checks.check(false, "critical preview exists"),
    }

    let blocked = preview_move(
        &fx.tasks,
        &fx.resources,
        &fx.assignments,
        &options_for(fx),
        &move_request(&fx.build, MONDAY),
    );
    match &blocked {
        Some(result) => {
            checks.check(result.status == "blocked", "build move is blocked");
            checks.check(!result.feasible, "blocked move is infeasible");
            checks.check(
                result.violated_dependencies.len() == 1,
                "blocked move reports one violation",
            );
            if let Some(violation) = result.violated_dependencies.first() {
                checks.check(violation.predecessor_id == fx.design, "violation predecessor");
                checks.check(violation.requested == MONDAY, "violation requested date");
                checks.check(violation.required == "2026-01-08", "violation required date");
            } else {
                checks.check(false, "violation exists");
            }
        }
        None => checks.check(false, "blocked preview exists"),
    }

    let mut unknown_assignments = fx.assignments.clone();
    unknown_assignments.push(Assignment {
        id: "unknown".to_string(),
        task_id: fx.launch.clone(),
        resource_id: fx.ana.clone(),
        units: 0.0,
        work_hours: 0.0,
        start_date: MONDAY.to_string(),
        end_date: MONDAY.to_string(),
    });
    let unknown_preview = preview_move(
        &fx.tasks,
        &fx.resources,
        &unknown_assignments,
        &options_for(fx),
        &move_request(&fx.review, TUESDAY),
    );
    match &unknown_preview {
        Some(result) => {
            checks.check(result.status == "unknown", "missing estimates make verdict unknown");
            checks.check(!result.feasible, "unknown verdict is not feasible");
        }
        None => checks.check(false, "unknown preview exists"),
    }

    let cycle_tasks = vec![
        Task {
            id: "a".to_string(),
            name: "A".to_string(),
            start_date: MONDAY.to_string(),
            end_date: None,
            duration_days: 2.0,
            is_milestone: false,
            dependencies: vec![Dependency {
                predecessor_id: "b".to_string(),
                dependency_type: "finish_to_start".to_string(),
                lag_days: 0,
            }],
        },
        Task {
            id: "b".to_string(),
            name: "B".to_string(),
            start_date: MONDAY.to_string(),
            end_date: None,
            duration_days: 2.0,
            is_milestone: false,
            dependencies: vec![Dependency {
                predecessor_id: "a".to_string(),
                dependency_type: "finish_to_start".to_string(),
                lag_days: 0,
            }],
        },
    ];
    let cycle_assignments = vec![Assignment {
        id: "cycle".to_string(),
        task_id: "a".to_string(),
        resource_id: fx.ana.clone(),
        units: 50.0,
        work_hours: 3.0,
        start_date: MONDAY.to_string(),
        end_date: MONDAY.to_string(),
    }];
    let cycle = preview_move(
        &cycle_tasks,
        &fx.resources,
        &cycle_assignments,
        &options_for(fx),
        &move_request("a", TUESDAY),
    );
    match cycle {
        Some(result) => {
            checks.check(result.status == "cycle", "cycle is rejected");
            checks.check(!result.feasible, "cycle is infeasible");
        }
        None => checks.check(false, "cycle preview exists"),
    }

    let snapped = preview_move(
        &fx.tasks,
        &fx.resources,
        &fx.assignments,
        &options_for(fx),
        &move_request(&fx.review, "2026-01-11"),
    );
    match snapped {
        Some(result) => {
            checks.check(result.move.snapped, "non-working target is snapped");
            checks.check(result.move.to_date == NEXT_MONDAY, "snapped target is next Monday");
        }
        None => checks.check(false, "snapped preview exists"),
    }

    checks.check(
        !is_stale(flexible.as_ref(), Some("rev-1")),
        "matching revision is not stale",
    );
    checks.check(
        is_stale(flexible.as_ref(), Some("rev-2")),
        "different revision is stale",
    );
    checks.check(is_stale(None, Some("rev-1")), "missing preview is stale");
    (flexible, critical)
}

#[test]
fn project_load_4088() {
    let mut checks = Checks::new();
    let fx = match fixture() {
        Some(value) => value,
        None => {
            checks.check(false, "fixture file is readable");
            checks.finish("4088_project_load");
            return;
        }
    };
    let model = check_fixture_shapes(&fx, &mut checks);
    let previews = check_preview_cases(&fx, &mut checks);
    check_contracts(&fx, &model, previews.0.as_ref(), previews.1.as_ref(), &mut checks);
    checks.finish("4088_project_load");
}
