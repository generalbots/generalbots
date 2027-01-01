//! Regression contract for serialized, idempotent XRM stage transitions.

#[test]
fn transition_locks_the_scoped_row_inside_its_own_transaction() {
    let source = include_str!("stage_transition.rs");
    let public = source
        .split("fn apply_stage_transition_locked")
        .next()
        .expect("public transition wrapper");
    let locked = source
        .split("fn apply_stage_transition_locked")
        .nth(1)
        .expect("locked transition implementation");
    assert!(public.contains("conn.transaction::<StageTransitionOutcome"));
    assert!(locked.contains(".filter(xrm_deals::branch_id.eq(transition.branch_id))\n        .for_update()"));
    assert!(locked.find(".for_update()").unwrap() < locked.find("let mut next").unwrap());
}
