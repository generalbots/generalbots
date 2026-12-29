use super::*;

fn fade(trigger: &str, duration_ms: i64, delay_ms: i64) -> TimelineEffectInput {
    TimelineEffectInput {
        id: String::new(),
        target_id: "A".to_string(),
        effect: "fade".to_string(),
        trigger: trigger.to_string(),
        duration_ms,
        delay_ms,
    }
}

fn ab_input(reversed: bool) -> TimelineInput {
    let mut a = fade("on_click", 500, 0);
    a.id = "fx-a".to_string();
    a.target_id = "el-a".to_string();
    let mut b = fade("after_previous", 300, 200);
    b.id = "fx-b".to_string();
    b.target_id = "el-b".to_string();
    let elements = if reversed {
        vec![
            TimelineElement { id: "el-b".to_string(), shape_id: 2 },
            TimelineElement { id: "el-a".to_string(), shape_id: 3 },
        ]
    } else {
        vec![
            TimelineElement { id: "el-a".to_string(), shape_id: 2 },
            TimelineElement { id: "el-b".to_string(), shape_id: 3 },
        ]
    };
    TimelineInput { elements, effects: vec![a, b] }
}

fn planned_ab(reversed: bool) -> TimelinePlan {
    match plan_slide_timeline(&ab_input(reversed)) {
        Ok(plan) => plan,
        Err(code) => panic!("unexpected refusal: {code}"),
    }
}

#[test]
fn ordered_fade_effects_plan_from_the_first_click() {
    let plan = planned_ab(false);
    assert_eq!(plan.total_ms, 1000);
    assert_eq!(plan.effects.len(), 2);
    assert_eq!(plan.effects[0].target_id, "el-a");
    assert_eq!((plan.effects[0].start_ms, plan.effects[0].end_ms), (0, 500));
    assert_eq!(plan.effects[0].node_type, "clickEffect");
    assert_eq!(plan.effects[1].target_id, "el-b");
    assert_eq!((plan.effects[1].start_ms, plan.effects[1].end_ms), (700, 1000));
    assert_eq!(plan.effects[1].node_type, "afterEffect");
    assert_eq!(plan.effects[1].delay_ms, 200);
    assert_eq!(plan.effects[1].duration_ms, 300);
    assert_eq!(plan.effects[0].group_index, plan.effects[1].group_index);
}

#[test]
fn reversed_paint_order_keeps_targets_and_click_then_after_order() {
    let input = TimelineInput {
        elements: ab_input(true).elements,
        effects: vec![ab_input(true).effects[1].clone(), ab_input(true).effects[0].clone()],
    };
    let plan = match plan_slide_timeline(&input) {
        Ok(plan) => plan,
        Err(code) => panic!("unexpected refusal: {code}"),
    };
    assert_eq!(plan.effects[0].target_id, "el-a");
    assert_eq!(plan.effects[0].shape_id, 3);
    assert_eq!(plan.effects[0].node_type, "clickEffect");
    assert_eq!((plan.effects[0].start_ms, plan.effects[0].end_ms), (0, 500));
    assert_eq!(plan.effects[1].target_id, "el-b");
    assert_eq!(plan.effects[1].shape_id, 2);
    assert_eq!(plan.effects[1].node_type, "afterEffect");
    assert_eq!((plan.effects[1].start_ms, plan.effects[1].end_ms), (700, 1000));
    assert_eq!(plan.total_ms, 1000);
}

#[test]
fn invalid_inputs_refuse_with_typed_codes() {
    let cases: Vec<(TimelineInput, &str)> = vec![
        (TimelineInput { elements: ab_input(false).elements, effects: vec![fade("on_click", 0, 0)] }, "invalid-duration"),
        (TimelineInput { elements: ab_input(false).elements, effects: vec![fade("on_click", -1, 0)] }, "invalid-duration"),
        (TimelineInput { elements: ab_input(false).elements, effects: vec![fade("on_click", 500, -2)] }, "invalid-delay"),
        (TimelineInput { elements: ab_input(false).elements, effects: vec![TimelineEffectInput { effect: "spiral".into(), ..fade("on_click", 500, 0) }] }, "unsupported-effect"),
        (TimelineInput { elements: ab_input(false).elements, effects: vec![fade("bounce", 500, 0)] }, "unsupported-trigger"),
        (TimelineInput { elements: ab_input(false).elements, effects: vec![TimelineEffectInput { target_id: "missing".into(), ..fade("on_click", 500, 0) }] }, "missing-target"),
        (TimelineInput {
            elements: vec![
                TimelineElement { id: "el-a".into(), shape_id: 2 },
                TimelineElement { id: "el-a".into(), shape_id: 3 },
            ],
            effects: vec![],
        }, "duplicate-target"),
    ];
    for (input, want) in cases {
        match plan_slide_timeline(&input) {
            Ok(_) => panic!("expected refusal {want}"),
            Err(code) => assert_eq!(code, want),
        }
    }
}

#[test]
fn text_protocol_round_trips_and_reports_refusals() {
    let input = ab_input(true);
    let text = encode_timeline_input(&input);
    let parsed = parse_text_input(&text);
    assert!(parsed.is_ok());
    let planned = plan_slide_timeline_text(&text);
    assert!(planned.starts_with("ok\nT\t1000\n"));
    assert!(planned.contains("R\t0\tclickEffect\tel-a\t3\tfade\tclick\t500\t0\t0\t500\tfx-a\n"));
    assert!(planned.contains("R\t0\tafterEffect\tel-b\t2\tfade\tafter\t300\t200\t700\t1000\tfx-b\n"));
    let bad = text.replace("F\t500\t0", "F\t0\t-2");
    assert_eq!(plan_slide_timeline_text(&bad), "refused\tinvalid-duration\n");
    let spiral = text.replace("fade\tafter", "spiral\tafter");
    assert_eq!(plan_slide_timeline_text(&spiral), "refused\tunsupported-effect\n");
    let missing = text.replace("el-b\t", "missing\t");
    assert_eq!(plan_slide_timeline_text(&missing), "refused\tmissing-target\n");
}
