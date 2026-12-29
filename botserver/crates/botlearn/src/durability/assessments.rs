use super::{catalog, grading, LearnError};
use crate::schema::{learn_quizzes, learn_user_progress};
use crate::types::{Quiz, QuizSubmission};
use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Integer, Jsonb, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
struct Attempt {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Integer)]
    attempt_number: i32,
    #[diesel(sql_type = Integer)]
    score: i32,
    #[diesel(sql_type = Integer)]
    max_score: i32,
    #[diesel(sql_type = Bool)]
    passed: bool,
    #[diesel(sql_type = Timestamptz)]
    started_at: DateTime<Utc>,
}

impl Attempt {
    fn result(&self, quiz_id: Uuid) -> Value {
        if self.max_score <= 0 {
            return Value::Null;
        }
        json!({
            "quiz_id": quiz_id, "attempt_number": self.attempt_number,
            "score": self.score, "max_score": self.max_score, "passed": self.passed,
            "percentage": f64::from(self.score) * 100.0 / f64::from(self.max_score),
        })
    }

    fn deadline(&self, quiz: &Quiz, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        // A reservation has zero available points. Every graded quiz has a positive total.
        if self.max_score != 0 {
            return None;
        }
        self.started_at.checked_add_signed(Duration::minutes(i64::from(quiz.time_limit_minutes?)))
            .filter(|end| *end > now)
    }
}

fn latest(conn: &mut PgConnection, user: Uuid, quiz: Uuid) -> Result<Option<Attempt>, LearnError> {
    Ok(diesel::sql_query(
        "SELECT id, attempt_number, score, max_score, passed, started_at
         FROM learn_quiz_attempts WHERE user_id = $1 AND quiz_id = $2
         ORDER BY attempt_number DESC, started_at DESC, id DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(user)
    .bind::<SqlUuid, _>(quiz)
    .get_result(conn).optional()?)
}

fn view(quiz: &Quiz, attempt: Option<&Attempt>, now: DateTime<Utc>) -> Result<Value, LearnError> {
    let expires_at = attempt.and_then(|a| a.deadline(quiz, now));
    let questions: Vec<_> = grading::questions(quiz)?.iter()
        .filter(|_| quiz.time_limit_minutes.is_none() || expires_at.is_some())
        .map(grading::Question::public).collect();
    Ok(json!({
        "id": quiz.id, "title": quiz.title, "course_id": quiz.course_id,
        "lesson_id": quiz.lesson_id, "passing_score": quiz.passing_score,
        "max_attempts": quiz.max_attempts, "time_limit_minutes": quiz.time_limit_minutes,
        "expires_at": expires_at, "questions": questions,
        "attempts": attempt.map_or(0, |a| a.attempt_number),
        "passed": attempt.is_some_and(|a| a.passed),
        "last_attempt": attempt.map(|a| a.result(quiz.id)),
    }))
}

pub(crate) fn accessible(
    conn: &mut PgConnection, user: Uuid, scope: Option<Uuid>, course: Uuid,
) -> Result<(), LearnError> {
    catalog::load_accessible_course(conn, course, user, scope)?
        .map(|_| ()).ok_or_else(|| LearnError::NotFound("Course not found".into()))
}

pub(crate) fn list(
    conn: &mut PgConnection, user: Uuid, scope: Option<Uuid>, course: Uuid,
) -> Result<Vec<Value>, LearnError> {
    accessible(conn, user, scope, course)?;
    let quizzes = learn_quizzes::table.filter(learn_quizzes::course_id.eq(course))
        .order((learn_quizzes::created_at, learn_quizzes::id)).load::<Quiz>(conn)?;
    quizzes.iter().map(|quiz| {
        let attempt = latest(conn, user, quiz.id)?;
        view(quiz, attempt.as_ref(), Utc::now())
    }).collect()
}

fn next_number(quiz: &Quiz, previous: Option<&Attempt>) -> Result<i32, LearnError> {
    let count = previous.map_or(0, |a| a.attempt_number);
    if quiz.max_attempts.is_some_and(|max| count >= max) {
        return Err(LearnError::Conflict("Quiz attempt limit reached".into()));
    }
    count.checked_add(1).ok_or_else(|| LearnError::Conflict("Too many attempts".into()))
}

fn reserve(
    conn: &mut PgConnection, user: Uuid, quiz: &Quiz, previous: Option<&Attempt>, now: DateTime<Utc>,
) -> Result<Attempt, LearnError> {
    let row = Attempt {
        id: Uuid::new_v4(), attempt_number: next_number(quiz, previous)?,
        score: 0, max_score: 0, passed: false, started_at: now,
    };
    diesel::sql_query(
        "INSERT INTO learn_quiz_attempts
         (id, quiz_id, user_id, attempt_number, score, max_score, passed, started_at)
         VALUES ($1,$2,$3,$4,0,0,false,$5)",
    )
    .bind::<SqlUuid, _>(row.id)
    .bind::<SqlUuid, _>(quiz.id)
    .bind::<SqlUuid, _>(user)
    .bind::<Integer, _>(row.attempt_number)
    .bind::<Timestamptz, _>(now)
    .execute(conn)?;
    Ok(row)
}

pub(crate) fn attempt(
    conn: &mut PgConnection, user: Uuid, scope: Option<Uuid>, id: Uuid,
    submission: Option<QuizSubmission>,
) -> Result<Value, LearnError> {
    conn.transaction(|tx| {
        let quiz = learn_quizzes::table.find(id).for_share().first::<Quiz>(tx).optional()?
            .ok_or_else(|| LearnError::NotFound("Quiz not found".into()))?;
        accessible(tx, user, scope, quiz.course_id)?;
        // Serialize starts, submissions, and certificate issuance on this enrollment.
        let enrollment = learn_user_progress::table
            .filter(learn_user_progress::user_id.eq(user))
            .filter(learn_user_progress::course_id.eq(quiz.course_id))
            .filter(learn_user_progress::lesson_id.is_null())
            .select(learn_user_progress::id).for_update().first::<Uuid>(tx).optional()?
            .ok_or_else(|| LearnError::Conflict("Enroll before taking the quiz".into()))?;
        let previous = latest(tx, user, id)?;
        if previous.as_ref().is_some_and(|a| a.passed) {
            return Err(LearnError::Conflict("Quiz already passed".into()));
        }
        let now = Utc::now();
        let active = previous.as_ref().and_then(|a| a.deadline(&quiz, now)).is_some();
        let Some(payload) = submission else {
            if active || quiz.time_limit_minutes.is_none() {
                return view(&quiz, previous.as_ref(), now);
            }
            let row = reserve(tx, user, &quiz, previous.as_ref(), now)?;
            return view(&quiz, Some(&row), now);
        };
        let (score, total) = grading::grade(&grading::questions(&quiz)?, &payload)?;
        let mut row = if quiz.time_limit_minutes.is_some() {
            previous.filter(|_| active)
                .ok_or_else(|| LearnError::Conflict("Start a timed attempt first".into()))?
        } else {
            reserve(tx, user, &quiz, previous.as_ref(), now)?
        };
        row.score = score;
        row.max_score = total;
        row.passed = i64::from(score) * 100 >= i64::from(total) * i64::from(quiz.passing_score);
        let percent = i32::try_from(i64::from(score) * 100 / i64::from(total))
            .map_err(|_| LearnError::Conflict("Invalid quiz score".into()))?;
        let elapsed = i32::try_from((now - row.started_at).num_minutes().max(0))
            .map_err(|_| LearnError::Conflict("Invalid attempt duration".into()))?;
        diesel::sql_query(
            "UPDATE learn_quiz_attempts SET score=$2, max_score=$3, passed=$4,
             answers=$5, completed_at=$6, time_taken_minutes=$7 WHERE id=$1",
        )
        .bind::<SqlUuid, _>(row.id)
        .bind::<Integer, _>(score)
        .bind::<Integer, _>(total)
        .bind::<Bool, _>(row.passed)
        .bind::<Jsonb, _>(json!(payload.answers))
        .bind::<Timestamptz, _>(now)
        .bind::<Integer, _>(elapsed)
        .execute(tx)?;
        diesel::update(learn_user_progress::table.find(enrollment))
            .set((
                learn_user_progress::quiz_attempts.eq(learn_user_progress::quiz_attempts + 1),
                learn_user_progress::quiz_score.eq(Some(percent)),
                learn_user_progress::last_accessed_at.eq(now),
            )).execute(tx)?;
        Ok(row.result(id))
    })
}

#[derive(diesel::QueryableByName)]
struct Eligibility {
    #[diesel(sql_type = Bool)]
    ready: bool,
    #[diesel(sql_type = Integer)]
    score: i32,
}

// One best passing percentage per quiz. Lesson-only courses retain a score of 100.
pub(super) fn passing_score(
    conn: &mut PgConnection, user: Uuid, course: Uuid,
) -> Result<Option<i32>, LearnError> {
    let result: Eligibility = diesel::sql_query(
        "SELECT count(*) = count(best) AS ready, COALESCE(floor(avg(best)),100)::int AS score
         FROM (SELECT q.id, max(100.0*a.score / NULLIF(a.max_score,0)) AS best
               FROM learn_quizzes q LEFT JOIN learn_quiz_attempts a
               ON a.quiz_id=q.id AND a.user_id=$1 AND a.passed AND a.max_score>0
               WHERE q.course_id=$2 GROUP BY q.id) grades",
    ).bind::<SqlUuid, _>(user).bind::<SqlUuid, _>(course).get_result(conn)?;
    Ok(result.ready.then_some(result.score))
}

#[cfg(test)]
#[path = "assessment_tests.rs"]
mod tests;
