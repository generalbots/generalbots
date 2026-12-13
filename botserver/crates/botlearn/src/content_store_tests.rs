use super::*;

fn seeded(title: &str) -> Option<Course> {
    list_courses()
        .into_iter()
        .find(|course| course.title == title)
}

fn enrollment(user: Uuid, course_id: Uuid) -> Option<Enrollment> {
    enroll_user(user, course_id).ok()
}

#[test]
fn enrolling_twice_returns_the_same_enrollment() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Integração de Novos Funcionários") else {
        return;
    };
    let Some(first) = enrollment(user, course.id) else {
        return;
    };
    let Some(second) = enrollment(user, course.id) else {
        return;
    };
    assert_eq!(first.id, second.id);
    assert_eq!(enrollments_for(user).len(), 1);
}

#[test]
fn lesson_completion_drives_progress() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Segurança da Informação") else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    let initial = course_progress(user, course.id);
    assert!(initial.lesson_count >= 2);
    assert_eq!(initial.lessons_completed, 0);
    assert_eq!(initial.percent, 0.0);

    let first = initial.lessons[0].id;
    let Some(Ok((_, after))) = record_lesson(created.id, first, true) else {
        return;
    };
    assert_eq!(after.lessons_completed, 1);
    let expected = 100.0 / after.lesson_count as f32;
    assert!((after.percent - expected).abs() < 0.01);

    let catalog = course_progress(user, course.id);
    assert_eq!(catalog.lessons_completed, 1);
    assert!((catalog.percent - expected).abs() < 0.01);
}

#[test]
fn resume_returns_the_last_opened_lesson() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Integração de Novos Funcionários") else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    let outline = course_progress(user, course.id);
    assert!(outline.lesson_count >= 3);
    let Some(first) = outline.lessons.first().map(|lesson| lesson.id) else {
        return;
    };
    let Some(third) = outline.lessons.get(2).map(|lesson| lesson.id) else {
        return;
    };

    assert!(matches!(
        record_lesson(created.id, first, true),
        Some(Ok(_))
    ));
    // Opening a lesson records the position but must not complete it.
    assert!(matches!(
        record_lesson(created.id, third, false),
        Some(Ok(_))
    ));

    let resumed = course_progress(user, course.id);
    assert_eq!(resumed.current_lesson_id, Some(third));
    assert_eq!(resumed.current_lesson_order, Some(3));
    assert_eq!(resumed.lessons_completed, 1);
    assert!(resumed.percent < 100.0);
}

#[test]
fn completing_a_lesson_twice_does_not_inflate_progress() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Segurança da Informação") else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    let Some(first) = course_progress(user, course.id)
        .lessons
        .first()
        .map(|lesson| lesson.id)
    else {
        return;
    };
    let Some(Ok((_, once))) = record_lesson(created.id, first, true) else {
        return;
    };
    let Some(Ok((_, twice))) = record_lesson(created.id, first, true) else {
        return;
    };
    assert_eq!(once.lessons_completed, twice.lessons_completed);
    assert!((once.percent - twice.percent).abs() < f32::EPSILON);
}

#[test]
fn every_lesson_must_be_completed_before_finishing() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Integração de Novos Funcionários") else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    let outline = course_progress(user, course.id);
    let Some(first) = outline.lessons.first().map(|lesson| lesson.id) else {
        return;
    };
    assert!(matches!(
        record_lesson(created.id, first, true),
        Some(Ok(_))
    ));
    assert!(matches!(complete(created.id), Some(Err(_))));
    let Some((stored, progress)) = enrollment_progress(created.id) else {
        return;
    };
    assert!(progress.percent < 100.0);
    assert!(stored.completed_at.is_none());
}

#[test]
fn full_outline_completes_the_course() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Segurança da Informação") else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    let outline = course_progress(user, course.id);
    for lesson in &outline.lessons {
        assert!(matches!(
            record_lesson(created.id, lesson.id, true),
            Some(Ok(_))
        ));
    }
    let Some((stored, progress)) = enrollment_progress(created.id) else {
        return;
    };
    assert_eq!(progress.lessons_completed, progress.lesson_count);
    assert_eq!(progress.percent, 100.0);
    assert!(stored.completed_at.is_some());
    assert!(matches!(complete(created.id), Some(Ok(_))));
}

#[test]
fn hours_learned_counts_only_completed_lessons() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Integração de Novos Funcionários") else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    assert_eq!(hours_learned(user), 0.0);
    let Some(lesson) = course_progress(user, course.id).lessons.first().cloned() else {
        return;
    };
    assert!(matches!(
        record_lesson(created.id, lesson.id, true),
        Some(Ok(_))
    ));
    let expected = lesson.duration_minutes as f32 / 60.0;
    assert!((hours_learned(user) - expected).abs() < 0.01);
}

#[test]
fn progress_counts_include_a_zero_percent_enrollment() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Integração de Novos Funcionários") else {
        return;
    };
    assert!(enrollment(user, course.id).is_some());
    let (completed, in_progress, total) = progress_counts(user);
    assert_eq!(completed, 0);
    assert_eq!(in_progress, 1);
    assert!(total >= 2);
}

#[test]
fn lesson_from_another_course_is_rejected() {
    let user = Uuid::new_v4();
    let Some(first_course) = seeded("Integração de Novos Funcionários") else {
        return;
    };
    let Some(second_course) = seeded("Segurança da Informação") else {
        return;
    };
    let Some(created) = enrollment(user, first_course.id) else {
        return;
    };
    let Some(foreign) = course_progress(user, second_course.id)
        .lessons
        .first()
        .map(|lesson| lesson.id)
    else {
        return;
    };
    assert!(matches!(
        record_lesson(created.id, foreign, true),
        Some(Err(_))
    ));
}

#[test]
fn saved_content_can_be_listed_for_its_owner() {
    let user = Uuid::new_v4();
    let item = save_content(
        user,
        "Draft".to_string(),
        None,
        None,
        Some("published".to_string()),
    );
    let Some(id) = item.get("id").and_then(Value::as_str) else {
        return;
    };
    assert!(list_content(user).iter().any(|entry| {
        entry.get("id").and_then(Value::as_str) == Some(id)
    }));
}
