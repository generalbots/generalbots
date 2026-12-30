//! Learn sample pack (#4750). The catalog resolves organization_id from the
//! active branch claim first. Child records inherit scope through their course.
//! Boot and explicit activation use the same IDs. Only the latter owns a run.

use super::{common, row_id};
use diesel::pg::Pg;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::Uuid as SqlUuid;
use uuid::Uuid;

pub(super) const TABLES: &[&str] = &[
    "learn_courses",
    "learn_lessons",
    "learn_user_progress",
    "learn_quizzes",
    "learn_quiz_attempts",
    "learn_certificates",
    "learn_course_assignments",
    "learn_paths",
    "learn_path_courses",
];

pub(super) const PLANNED_ROWS: usize = 22;

// Bind row IDs first, then foreign keys in the order used by the statement.
// All SQL is static. Untargeted conflicts also respect the migration's partial
// enrollment and lesson indexes when a learner already has a different row ID.
struct Batch {
    table: &'static str,
    keys: &'static [&'static str],
    refs: &'static [&'static str],
    sql: &'static str,
}

const BATCHES: &[Batch] = &[
    Batch {
        table: "learn_courses",
        keys: &["handoff", "privacy", "writing"],
        refs: &["branch", "user"],
        sql: r#"INSERT INTO learn_courses
            (id, organization_id, title, description, category, difficulty, duration_minutes,
             is_mandatory, due_days, is_published, created_by)
            VALUES
            ($1, $4, 'Sample team handoffs', 'Prepare a clear handoff for the next shift.',
             'Onboarding', 'beginner', 30, true, 14, true, $5),
            ($2, $4, 'Sample data privacy', 'Choose safe examples for training.',
             'Compliance', 'beginner', 10, false, NULL, true, $5),
            ($3, $4, 'Sample concise writing', 'Write a short, actionable update.',
             'Skills', 'beginner', 10, false, NULL, true, $5)
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_lessons",
        keys: &["summary", "owner", "followup", "safe-data", "update"],
        refs: &["handoff", "privacy", "writing"],
        sql: r#"INSERT INTO learn_lessons
            (id, course_id, title, content, content_type, lesson_order, duration_minutes, attachments)
            VALUES
            ($1, $6, 'Summarize the shift', 'List what changed and which tasks remain open.', 'text', 1, 10, '[]'),
            ($2, $6, 'Name an owner', 'Give each open task one owner and a due date.', 'text', 2, 10, '[]'),
            ($3, $6, 'Confirm receipt', 'Ask the next shift to confirm the handoff and flag blockers.', 'text', 3, 10, '[]'),
            ($4, $7, 'Use synthetic data', 'Use fictional examples in training. Leave customer records out.', 'text', 1, 10, '[]'),
            ($5, $8, 'Lead with the action', 'Start with the requested action, then give the deadline and context.', 'text', 1, 10, '[]')
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_user_progress",
        keys: &["resume", "summary-done", "owner-started", "graduate", "safe-done"],
        refs: &["user", "handoff", "privacy", "summary", "owner", "safe-data"],
        sql: r#"INSERT INTO learn_user_progress
            (id, user_id, course_id, lesson_id, status, quiz_score, quiz_attempts, time_spent_minutes,
             started_at, completed_at, last_accessed_at)
            VALUES
            ($1, $6, $7, NULL, 'in_progress', NULL, 0, 15, '2026-01-06 09:00Z', NULL, '2026-01-06 09:15Z'),
            ($2, $6, $7, $9, 'completed', NULL, 0, 10, '2026-01-06 09:00Z', '2026-01-06 09:10Z', '2026-01-06 09:10Z'),
            ($3, $6, $7, $10, 'in_progress', NULL, 0, 5, '2026-01-06 09:10Z', NULL, '2026-01-06 09:15Z'),
            ($4, $6, $8, NULL, 'completed', 100, 1, 10, '2026-01-05 09:00Z', '2026-01-05 09:10Z', '2026-01-05 09:10Z'),
            ($5, $6, $8, $11, 'completed', 100, 1, 10, '2026-01-05 09:00Z', '2026-01-05 09:10Z', '2026-01-05 09:10Z')
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_quizzes",
        keys: &["privacy-quiz", "handoff-quiz"],
        refs: &["safe-data", "privacy", "privacy-question", "followup", "handoff", "handoff-question"],
        sql: r#"INSERT INTO learn_quizzes
            (id, lesson_id, course_id, title, passing_score, max_attempts, questions)
            VALUES ($1, $3, $4, 'Choose training data', 70, 3,
                jsonb_build_array(jsonb_build_object(
                    'id', $5, 'text', 'Which data belongs in a training example?',
                    'question_type', 'single_choice', 'points', 100,
                    'options', jsonb_build_array(
                        jsonb_build_object('text', 'Fictional records', 'is_correct', true),
                        jsonb_build_object('text', 'Customer records', 'is_correct', false)),
                    'correct_answers', jsonb_build_array(0),
                    'explanation', 'Fictional records protect customer privacy.'))),
            ($2, $6, $7, 'Check the handoff', 70, 3,
                jsonb_build_array(jsonb_build_object(
                    'id', $8, 'text', 'What does each open task need?',
                    'question_type', 'single_choice', 'points', 100,
                    'options', jsonb_build_array(
                        jsonb_build_object('text', 'Only a description', 'is_correct', false),
                        jsonb_build_object('text', 'An owner and a due date', 'is_correct', true)),
                    'correct_answers', jsonb_build_array(1),
                    'explanation', 'An owner and a due date make the next step clear.')))
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_quiz_attempts",
        keys: &["privacy-attempt"],
        refs: &["privacy-quiz", "user", "privacy-question"],
        sql: r#"INSERT INTO learn_quiz_attempts
            (id, quiz_id, user_id, attempt_number, score, max_score, passed, time_taken_minutes,
             answers, started_at, completed_at)
            VALUES ($1, $2, $3, 1, 100, 100, true, 2, jsonb_build_object(CAST($4 AS text), jsonb_build_array(0)),
                    '2026-01-05 09:08Z', '2026-01-05 09:10Z')
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_certificates",
        keys: &["privacy-certificate"],
        refs: &["user", "privacy"],
        sql: r#"INSERT INTO learn_certificates
            (id, user_id, course_id, issued_at, score, verification_code)
            VALUES ($1, $2, $3, '2026-01-05 09:10Z', 100, 'GB-SAMPLE-' || CAST($1 AS text))
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_course_assignments",
        keys: &["handoff-assignment"],
        refs: &["handoff", "user"],
        sql: r#"INSERT INTO learn_course_assignments
            (id, course_id, user_id, assigned_by, is_mandatory, assigned_at, due_date, reminder_sent)
            VALUES ($1, $2, $3, $3, true, '2026-01-06 09:00Z', '2026-01-20 09:00Z', false)
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_paths",
        keys: &["orientation"],
        refs: &["branch", "user"],
        sql: r#"INSERT INTO learn_paths
            (id, organization_id, name, description, is_published, created_by)
            VALUES ($1, $2, 'Sample orientation', 'Protect data, hand off work and write clearly.', true, $3)
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
    Batch {
        table: "learn_path_courses",
        keys: &["path-privacy", "path-handoff", "path-writing"],
        refs: &["orientation", "privacy", "handoff", "writing"],
        sql: r#"INSERT INTO learn_path_courses (id, path_id, course_id, course_order, is_required)
            VALUES ($1, $4, $5, 1, true), ($2, $4, $6, 2, true), ($3, $4, $7, 3, false)
            ON CONFLICT DO NOTHING RETURNING id"#,
    },
];

#[derive(diesel::QueryableByName)]
struct Inserted {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

pub(crate) fn seed(
    conn: &mut PgConnection,
    branch: Uuid,
    user: Uuid,
    run: Option<Uuid>,
) -> Result<usize, String> {
    common::atomic(conn, |conn| {
        let mut inserted = 0;
        for batch in BATCHES {
            let mut query = sql_query(batch.sql).into_boxed::<Pg>();
            for &key in batch.keys.iter().chain(batch.refs) {
                let id = match key {
                    "branch" => branch,
                    "user" => user,
                    _ => row_id(branch, "learn", key),
                };
                query = query.bind::<SqlUuid, _>(id);
            }
            let rows = query
                .load::<Inserted>(conn)
                .map_err(|error| format!("seed {}: {error}", batch.table))?;
            inserted += rows.len();
            // Only claim rows this activation created. A conflict may belong
            // to a pre-existing enrollment or to the dedicated boot fixture.
            if let Some(run) = run {
                for row in rows {
                    common::record(conn, run, branch, "learn", batch.table, row.id)?;
                }
            }
        }
        Ok(inserted)
    })
}
