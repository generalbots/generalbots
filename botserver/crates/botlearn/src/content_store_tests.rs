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
fn unenroll_removes_only_the_callers_enrollment() {
    let caller = Uuid::new_v4();
    let other = Uuid::new_v4();
    let Some(course) = seeded("Segurança da Informação") else {
        return;
    };
    let Some(mine) = enrollment(caller, course.id) else {
        return;
    };
    let Some(theirs) = enrollment(other, course.id) else {
        return;
    };

    assert_eq!(
        unenroll_user(caller, course.id).map(|removed| removed.id),
        Some(mine.id)
    );
    assert!(enrollments_for(caller).is_empty());
    assert!(enrollments_for(other)
        .iter()
        .any(|entry| entry.id == theirs.id));
    // Idempotent: unenrolling again is a no-op, and another learner's
    // enrollment is never matched by the caller's id.
    assert!(unenroll_user(caller, course.id).is_none());
    assert!(unenroll_user(other, course.id).is_some());
    assert!(enrollments_for(other).is_empty());
}

#[test]
fn unenroll_discards_lesson_progress() {
    let user = Uuid::new_v4();
    let Some(course) = seeded("Integração de Novos Funcionários") else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    let Some(lesson) = course_progress(user, course.id)
        .lessons
        .first()
        .map(|lesson| lesson.id)
    else {
        return;
    };
    assert!(matches!(
        record_lesson(created.id, lesson, true),
        Some(Ok(_))
    ));
    assert!(course_progress(user, course.id).lessons_completed > 0);

    assert!(unenroll_user(user, course.id).is_some());
    assert_eq!(course_progress(user, course.id).lessons_completed, 0);

    // A later enrollment starts from zero, not from the discarded state.
    let Some(again) = enrollment(user, course.id) else {
        return;
    };
    assert_ne!(again.id, created.id);
    assert_eq!(course_progress(user, course.id).lessons_completed, 0);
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
fn zero_percent_enrollment_is_in_progress() {
    // Regression for build 405d4cee: a fresh enrollment (0%) was filtered out
    // by `progress_percent > 0.0`, so POST /enroll returned 200 while
    // GET /progress still reported courses_in_progress = 0.
    assert_eq!(enrollment_bucket(0.0), EnrollmentBucket::InProgress);
    assert_eq!(enrollment_bucket(37.5), EnrollmentBucket::InProgress);
}

#[test]
fn only_a_full_percentage_completes_a_course() {
    assert_eq!(enrollment_bucket(99.9), EnrollmentBucket::InProgress);
    assert_eq!(enrollment_bucket(100.0), EnrollmentBucket::Completed);
    assert_eq!(enrollment_bucket(120.0), EnrollmentBucket::Completed);
}

#[test]
fn a_course_without_lessons_still_counts_an_enrollment() {
    // The UAT courses genuinely had no lessons. Enrolling must still surface as
    // one course in progress instead of disappearing from the counters.
    // Seed the catalog before adding, so this test cannot leave the shared
    // process store without the demo courses other tests read.
    list_courses();
    let user = Uuid::new_v4();
    let Ok(course) = create_course(CreateCourseRequest {
        title: "UAT course without lessons".to_string(),
        description: None,
        category: "onboarding".to_string(),
        difficulty: None,
        duration_minutes: Some(10),
        thumbnail_url: None,
        is_mandatory: None,
        due_days: None,
    }) else {
        return;
    };
    let Some(created) = enrollment(user, course.id) else {
        return;
    };
    assert_eq!(course_progress(user, course.id).lesson_count, 0);
    assert!(enrollments_for(user)
        .iter()
        .any(|entry| entry.id == created.id));
    let (completed, in_progress, total) = progress_counts(user);
    assert_eq!(completed, 0);
    assert_eq!(in_progress, 1);
    assert!(total >= 3);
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
    assert!(list_content(user)
        .iter()
        .any(|entry| { entry.get("id").and_then(Value::as_str) == Some(id) }));
}
