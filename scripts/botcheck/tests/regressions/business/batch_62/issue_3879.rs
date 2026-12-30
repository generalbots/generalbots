use super::goal_seek_model::{GoalDialog, GoalEnv, SolveResult};
use super::support::{require_text, suite};

fn close_to(actual: f64, expected: f64, tolerance: f64) -> bool {
    actual.is_finite() && (actual - expected).abs() <= tolerance
}

fn assert_trace(result: &SolveResult, expected_root: f64, label: &str) {
    let trace = &result.iterations;
    assert!(
        trace.len() >= 2,
        "{label}: iteration trace is too short"
    );
    for (at, item) in trace.iter().enumerate() {
        assert_eq!(
            item.index, at,
            "{label}: iteration index {} at position {at}",
            item.index
        );
        assert!(
            item.value.is_finite(),
            "{label}: non-finite value at iteration {at}"
        );
        assert!(
            item.residual.is_finite(),
            "{label}: non-finite residual at iteration {at}"
        );
    }
    let Some(last) = trace.last() else {
        assert!(false, "{label}: missing last iteration");
        return;
    };
    assert!(
        close_to(last.value, expected_root, 1e-6),
        "{label}: last iteration value {} != {expected_root}",
        last.value
    );
    assert!(
        close_to(last.residual, 0.0, 1e-6),
        "{label}: last iteration residual {}",
        last.residual
    );
    assert!(
        trace.iter().any(|item| {
            close_to(item.value, expected_root, 1e-6) && close_to(item.residual, 0.0, 1e-6)
        }),
        "{label}: the winning candidate is absent from the trace"
    );
}

fn solve_case(seed: f64, goal: &str, expected_root: f64) {
    let env = GoalEnv::new(seed);
    let result = env.solve("B1", goal, "A1");
    assert!(
        result.converged,
        "target {goal} from {seed} did not converge: {}",
        result.reason
    );
    assert_eq!(
        result.reason, "ok",
        "target {goal} from {seed} reason"
    );
    assert_eq!(
        result.engine, "local",
        "expected the local evaluator"
    );
    assert!(
        close_to(result.value, expected_root, 1e-6),
        "target {goal} from {seed} solved to {}, expected {expected_root}",
        result.value
    );
    assert!(
        close_to(result.residual, 0.0, 1e-6),
        "target {goal} residual {}",
        result.residual
    );
    assert_trace(&result, expected_root, &format!("target {goal} from {seed}"));
    assert_eq!(
        env.mutations, 0,
        "Solve mutated {} cell(s)",
        env.mutations
    );
    assert_eq!(env.writes, 0, "Solve wrote {} workbook cell(s)", env.writes);
}

#[test]
fn sheet_goalseek_bracket_3879() {
    let solver = suite("sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js");
    require_text(
        &solver,
        "// #3879 — Goal Seek math",
        "solver is the shipped Goal Seek module",
    );
    require_text(&solver, "const MAX_BRACKET = 50;", "bounded bracket constant");
    require_text(&solver, "\"nobacket\"", "failed bracket reason");
    require_text(
        &solver,
        "const rh = residual(hint);",
        "solver records the winning linear hint as an iteration",
    );
    require_text(
        &solver,
        "record(hint, rh);",
        "linear hint is written to the trace",
    );
    let dialog = suite("sheet/js/modules-sheet-advanced/41_structured_goalseek.js");
    require_text(
        &dialog,
        "function renderIterations(host, iterations)",
        "dialog renders the iteration table",
    );
    require_text(
        &dialog,
        "if (lastSolution.converged) {",
        "dialog checks convergence before enabling Apply",
    );
    require_text(
        &dialog,
        "apply.disabled = false;",
        "converged solve enables Apply",
    );
    require_text(
        &dialog,
        "apply.disabled = true;",
        "failed solve keeps Apply disabled",
    );

    // Targets at and beyond the old bracket boundary converge.
    solve_case(0.0, "100", 50.0);
    solve_case(0.0, "102", 51.0);
    solve_case(0.0, "2000", 1000.0);

    // Negative targets and a nonzero seed converge to the same root.
    solve_case(0.0, "-102", -51.0);
    solve_case(1.0, "102", 51.0);

    // An unsolvable constant formula reports its probes.
    let env = GoalEnv::new(0.0);
    let result = env.solve("C1", "100", "A1");
    assert!(!result.converged, "a constant formula reported convergence");
    assert_eq!(
        result.reason, "nobacket",
        "unexpected reason: {}",
        result.reason
    );
    assert!(
        result.iterations.len() > 1,
        "the failed solve kept no probe trace"
    );
    let Some(first) = result.iterations.first() else {
        assert!(false, "failed solve has no iterations");
        return;
    };
    assert!(
        close_to(first.value, 0.0, 1e-9),
        "the failed trace lost its starting point"
    );
    assert!(
        close_to(first.residual, -95.0, 1e-6),
        "the failed trace lost its first residual"
    );
    assert!(
        result
            .iterations
            .iter()
            .all(|item| close_to(item.residual, -95.0, 1e-6)),
        "the constant formula produced a changing residual"
    );
    assert_eq!(
        env.mutations, 0,
        "the failed Solve mutated the workbook"
    );
    assert_eq!(env.writes, 0, "the failed Solve wrote workbook cells");

    // The dialog shows the winning iteration and keeps Apply off on failure.
    let dialog_env = GoalEnv::new(0.0);
    let mut goalseek = GoalDialog::open();
    assert!(goalseek.open, "Goal Seek dialog opens");
    assert_eq!(goalseek.title, "Goal Seek");
    assert!(goalseek.inputs.len() >= 3, "goal seek inputs missing");
    goalseek.set_input(0, "B1");
    goalseek.set_input(1, "102");
    goalseek.set_input(2, "A1");
    goalseek.solve(&dialog_env);
    assert!(
        !goalseek.apply_disabled,
        "the 102-from-zero solve did not offer Apply"
    );
    assert!(
        goalseek.result_text.contains("51"),
        "the preview did not show 51: {}",
        goalseek.result_text
    );
    assert!(
        goalseek.rows.len() >= 2,
        "the dialog rendered {} iteration row(s)",
        goalseek.rows.len()
    );
    let Some(last) = goalseek.rows.last() else {
        assert!(false, "dialog rendered no rows");
        return;
    };
    assert_eq!(
        last.1, "51",
        "the last rendered iteration value is {}",
        last.1
    );
    assert_eq!(
        last.2, "0",
        "the last rendered iteration residual is {}",
        last.2
    );
    assert_eq!(
        dialog_env.mutations, 0,
        "Solve mutated {} cell(s)",
        dialog_env.mutations
    );
    assert_eq!(
        dialog_env.writes, 0,
        "Solve wrote {} workbook cell(s)",
        dialog_env.writes
    );

    // The constant formula cannot reach 100: the trace is shown, Apply stays off.
    goalseek.set_input(0, "C1");
    goalseek.set_input(1, "100");
    goalseek.solve(&dialog_env);
    assert!(
        goalseek.apply_disabled,
        "a failed solve left Apply enabled"
    );
    assert!(
        !goalseek.result_text.contains("Solution"),
        "a failed solve still announced a solution: {}",
        goalseek.result_text
    );
    assert!(
        goalseek.rows.len() > 1,
        "the failed solve rendered no iteration rows"
    );
}
