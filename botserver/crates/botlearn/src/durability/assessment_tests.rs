use super::*;

fn quiz() -> Quiz {
    Quiz {
        id: Uuid::new_v4(),
        course_id: Uuid::new_v4(),
        lesson_id: None,
        title: "Assessment".into(),
        passing_score: 70,
        max_attempts: Some(1),
        time_limit_minutes: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        questions: json!([
            {"id":"q1","text":"Select one","question_type":"single_choice","points":1,
             "options":[{"text":"A","is_correct":true},{"text":"B","is_correct":false}],
             "correct_answers":[0],"explanation":"private"},
            {"id":"q2","text":"Select two","question_type":"multiple_choice","points":3,
             "options":[{"text":"A"},{"text":"B"},{"text":"C"}],"correct_answers":[0,2]}
        ]),
    }
}

fn submission(first: Vec<usize>, second: Vec<usize>) -> QuizSubmission {
    QuizSubmission { answers: [("q1".into(), first), ("q2".into(), second)].into() }
}

#[test]
fn public_quiz_never_serializes_grading_keys() -> Result<(), LearnError> {
    let response = view(&quiz(), None, Utc::now())?;
    assert_eq!(response["questions"][0]["id"], "q1");
    assert_eq!(response["questions"][0]["options"][0], json!({"text":"A"}));
    assert!(response["last_attempt"].is_null());
    for key in ["is_correct", "correct_answers", "explanation", "private"] {
        assert!(!response.to_string().contains(key));
    }
    Ok(())
}

#[test]
fn weighted_exact_sets_accept_reordered_answers_and_reject_invalid_indices() -> Result<(), LearnError> {
    let items = grading::questions(&quiz())?;
    assert_eq!(grading::grade(&items, &submission(vec![1], vec![2, 0]))?, (3, 4));
    assert_eq!(grading::grade(&items, &submission(vec![0], vec![2]))?, (1, 4));
    for invalid in [
        submission(vec![], vec![0]),
        submission(vec![1, 0], vec![0]),
        submission(vec![1], vec![2, 2]),
        submission(vec![0], vec![3]),
        QuizSubmission { answers: [("q1".into(), vec![0]), ("unknown".into(), vec![2])].into() },
    ] {
        assert!(matches!(grading::grade(&items, &invalid), Err(LearnError::BadRequest(_))));
    }
    Ok(())
}

#[test]
fn malformed_keys_and_overflow_are_rejected_before_scoring() {
    let mut sample = quiz();
    sample.questions[0]["points"] = json!(i32::MAX);
    assert!(grading::questions(&sample).is_err());
    sample.questions[0]["points"] = json!(1);
    sample.questions[0]["correct_answers"] = json!([9]);
    assert!(grading::questions(&sample).is_err());
    sample.questions[0]["correct_answers"] = json!([1]);
    sample.questions[0]["id"] = json!("q2");
    assert!(grading::questions(&sample).is_err());
}

#[test]
fn timed_attempt_resumes_until_deadline_and_consumes_one_slot() -> Result<(), LearnError> {
    let mut sample = quiz();
    sample.time_limit_minutes = Some(15);
    let now = Utc::now();
    let mut attempt = Attempt {
        id: Uuid::new_v4(), attempt_number: next_number(&sample, None)?,
        score: 0, max_score: 0, passed: false, started_at: now,
    };
    assert_eq!(view(&sample, None, now)?["questions"], json!([]));
    let active = view(&sample, Some(&attempt), now + Duration::minutes(14))?;
    assert_eq!(active["expires_at"], json!(now + Duration::minutes(15)));
    assert_eq!(active["questions"][1]["id"], "q2");
    assert!(active["last_attempt"].is_null());
    assert!(attempt.deadline(&sample, now + Duration::minutes(15)).is_none());
    assert!(matches!(next_number(&sample, Some(&attempt)), Err(LearnError::Conflict(_))));
    attempt.score = 3;
    attempt.max_score = 4;
    attempt.passed = true;
    let finished = view(&sample, Some(&attempt), now)?;
    assert_eq!(finished["last_attempt"]["percentage"], json!(75.0));
    assert_eq!(finished["passed"], true);
    assert!(finished["expires_at"].is_null());
    Ok(())
}
