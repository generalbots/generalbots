use super::*;

fn step(path_id: Uuid, course_order: i32, is_required: bool, completed: bool) -> Step {
    Step {
        path_id, course_order, is_required, completed, course_id: Uuid::new_v4(),
        title: format!("Course {course_order}"), description: None, name: "Path".into(),
    }
}

#[test]
fn next_required_course_skips_optional_steps_and_separates_paths() {
    let path = Uuid::new_v4();
    let mut steps = [
        step(path, 1, false, false),
        step(path, 2, true, true),
        step(path, 3, true, false),
        step(Uuid::new_v4(), 1, false, false),
    ];
    let paths = paths_from(&steps);
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0]["next_course_id"], json!(steps[2].course_id));
    assert_eq!(paths[1]["next_course_id"], json!(steps[3].course_id));
    steps[2].completed = true;
    let finished = paths_from(&steps);
    assert_eq!(finished[0]["completed"], true);
    assert!(finished[0]["next_course_id"].is_null());
    assert_eq!(finished[1]["completed"], false);
    assert!(paths_from(&[]).is_empty());
}

#[test]
fn awards_use_the_first_qualifying_date_and_stable_learner_ids() {
    let user = Uuid::new_v4();
    let now = Utc::now();
    let mut events: Vec<_> = (0..5).map(|days| Milestone {
        action: "course_complete".into(),
        earned_at: now + chrono::Duration::days(days),
    }).collect();
    assert!(earned(user, &[]).is_empty());
    assert_eq!(earned(user, &events[..4]).len(), 1);
    for _ in 0..2 {
        events.push(Milestone { action: "quiz_perfect".into(), earned_at: now });
    }
    let badges = earned(user, &events);
    assert_eq!(badges.len(), 3);
    assert!(badges.iter().any(|a| a.badge_type == "five_courses" && a.earned_at == events[4].earned_at));
    assert_eq!(badges[0].id, earned(user, &events)[0].id);
    assert_ne!(badges[0].id, earned(Uuid::new_v4(), &events)[0].id);
    let summary = crate::durability::progress_summary_value(user, 0.0, 5, 0, 5);
    let empty = with_badges(summary.clone(), &[]);
    assert_eq!(empty["badges"], json!([]));
    assert_eq!(empty["unavailable"], json!(["streak","longest_streak","avg_session"]));
    let filled = with_badges(summary, &badges);
    assert_eq!(filled["badges"][0]["id"], "first_course");
    assert_eq!(filled["badges"][0]["date"], now.format("%Y-%m-%d").to_string());
}
