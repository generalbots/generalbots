use axum::http::StatusCode;
use diesel::RunQueryDsl;
use crate::db;

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    ensure_schema_on(&mut conn)
}

pub(crate) fn ensure_schema_on(conn: &mut diesel::PgConnection) -> Result<(), (StatusCode, String)> {
    for sql in [
        "CREATE TABLE IF NOT EXISTS hr_employees (
            id UUID PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL DEFAULT '',
            department VARCHAR(100) NOT NULL DEFAULT '', role VARCHAR(100) NOT NULL DEFAULT '',
            status VARCHAR(30) NOT NULL DEFAULT 'active', hired_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS hr_recruitment (
            id UUID PRIMARY KEY, position TEXT NOT NULL, department VARCHAR(100) NOT NULL DEFAULT '',
            status VARCHAR(30) NOT NULL DEFAULT 'open', candidates BIGINT NOT NULL DEFAULT 0,
            opened_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS hr_attendance (
            id UUID PRIMARY KEY, employee_id UUID NOT NULL, date DATE NOT NULL,
            clock_in TIMESTAMPTZ NOT NULL, clock_out TIMESTAMPTZ,
            hours_worked NUMERIC(8,2) NOT NULL DEFAULT 0,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS hr_review_cycles (
            id UUID PRIMARY KEY, name TEXT NOT NULL, start_date DATE NOT NULL,
            end_date DATE NOT NULL, status VARCHAR(30) NOT NULL DEFAULT 'draft',
            completed BIGINT NOT NULL DEFAULT 0, total BIGINT NOT NULL DEFAULT 0,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS hr_goals (
            id UUID PRIMARY KEY, employee_id UUID NOT NULL, title TEXT NOT NULL,
            completion INTEGER NOT NULL DEFAULT 0, due_date DATE NOT NULL,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "ALTER TABLE hr_employees ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
        "ALTER TABLE hr_attendance ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
        "ALTER TABLE hr_review_cycles ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
        "ALTER TABLE hr_employees ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ",
        "ALTER TABLE hr_employees
            ADD COLUMN IF NOT EXISTS location TEXT NOT NULL DEFAULT '',
            ADD COLUMN IF NOT EXISTS manager TEXT NOT NULL DEFAULT '',
            ADD COLUMN IF NOT EXISTS employment_type TEXT NOT NULL DEFAULT '',
            ADD COLUMN IF NOT EXISTS salary NUMERIC(14,2) CHECK (salary >= 0)",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ",
        // #4442 — explicit publication fields. Existing vacancies stay private
        // until an authorized HR user publishes them.
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS public_slug TEXT",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS public_organization TEXT",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS employer TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS description TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS location TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS work_mode VARCHAR(20) NOT NULL DEFAULT 'onsite'",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS employment_type VARCHAR(30) NOT NULL DEFAULT 'full-time'",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS duties TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS public_language VARCHAR(10) NOT NULL DEFAULT 'en'",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS published_at TIMESTAMPTZ",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS closed_at TIMESTAMPTZ",
        "ALTER TABLE hr_recruitment ADD COLUMN IF NOT EXISTS application_deadline DATE",
        "CREATE UNIQUE INDEX IF NOT EXISTS hr_recruitment_branch_public_slug
            ON hr_recruitment (branch_id, public_slug) WHERE public_slug IS NOT NULL",
        "CREATE UNIQUE INDEX IF NOT EXISTS hr_recruitment_public_organization_slug
            ON hr_recruitment (public_organization, public_slug)
            WHERE public_slug IS NOT NULL AND public_organization IS NOT NULL",
        // #4442 — vacancy-specific applications; one contact per vacancy,
        // separate rows for separate openings.
        "CREATE TABLE IF NOT EXISTS hr_job_applications (
            id UUID PRIMARY KEY,
            vacancy_id UUID NOT NULL,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            full_name TEXT NOT NULL,
            email TEXT NOT NULL,
            phone TEXT NOT NULL DEFAULT '',
            cover_letter TEXT NOT NULL DEFAULT '',
            request_key TEXT NOT NULL DEFAULT '',
            status VARCHAR(20) NOT NULL DEFAULT 'received',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW())",
        "CREATE UNIQUE INDEX IF NOT EXISTS hr_job_applications_vacancy_email
            ON hr_job_applications (vacancy_id, lower(email))",
        "CREATE INDEX IF NOT EXISTS hr_job_applications_branch_vacancy
            ON hr_job_applications (branch_id, vacancy_id)",
        "ALTER TABLE hr_review_cycles ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ",
        "ALTER TABLE hr_goals ADD COLUMN IF NOT EXISTS branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'",
        "CREATE TABLE IF NOT EXISTS hr_payroll_runs (
            id UUID PRIMARY KEY, period_label TEXT NOT NULL,
            employee_count BIGINT NOT NULL DEFAULT 0,
            gross NUMERIC(14,2) NOT NULL DEFAULT 0, net NUMERIC(14,2) NOT NULL DEFAULT 0,
            taxes NUMERIC(14,2) NOT NULL DEFAULT 0,
            status VARCHAR(30) NOT NULL DEFAULT 'completed', run_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS hr_benefits (
            id UUID PRIMARY KEY, plan TEXT NOT NULL, provider TEXT NOT NULL DEFAULT '',
            type VARCHAR(50) NOT NULL DEFAULT '', enrolled BIGINT NOT NULL DEFAULT 0,
            monthly_cost NUMERIC(12,2) NOT NULL DEFAULT 0, status VARCHAR(30) NOT NULL DEFAULT 'active',
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS hr_training_courses (
            id UUID PRIMARY KEY, course TEXT NOT NULL, provider TEXT NOT NULL DEFAULT '',
            duration TEXT NOT NULL DEFAULT '', assigned BIGINT NOT NULL DEFAULT 0,
            completed BIGINT NOT NULL DEFAULT 0, status VARCHAR(30) NOT NULL DEFAULT 'open',
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        // #3444 — one explicit review per contact; no silent reclassification.
        "CREATE TABLE IF NOT EXISTS hr_candidate_reviews (
            id UUID PRIMARY KEY, contact_id UUID NOT NULL,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            disposition VARCHAR(20) NOT NULL, reason TEXT NOT NULL DEFAULT '',
            vacancy_id UUID, actor_email TEXT NOT NULL DEFAULT '',
            reviewed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            UNIQUE (branch_id, contact_id))",
        "CREATE UNIQUE INDEX IF NOT EXISTS hr_candidate_reviews_branch_contact
            ON hr_candidate_reviews (branch_id, contact_id)",
        // #4747 — HR workforce requests surfaced by the MVP fixture and UI.
        "CREATE TABLE IF NOT EXISTS hr_time_off_requests (
            id UUID PRIMARY KEY, employee_id UUID NOT NULL,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            start_date DATE NOT NULL, end_date DATE NOT NULL,
            request_type VARCHAR(40) NOT NULL DEFAULT 'vacation',
            reason TEXT NOT NULL DEFAULT '', status VARCHAR(20) NOT NULL DEFAULT 'pending',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW())",
        "CREATE TABLE IF NOT EXISTS hr_onboarding_tasks (
            id UUID PRIMARY KEY, employee_id UUID NOT NULL,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
            title TEXT NOT NULL, due_date DATE NOT NULL,
            status VARCHAR(20) NOT NULL DEFAULT 'pending',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW())",
        "CREATE INDEX IF NOT EXISTS hr_time_off_branch_created
            ON hr_time_off_requests (branch_id, created_at DESC)",
        "CREATE INDEX IF NOT EXISTS hr_onboarding_branch_due
            ON hr_onboarding_tasks (branch_id, due_date ASC)",
    ] {
        diesel::sql_query(sql).execute(conn).map_err(db::map_diesel_err)?;
    }
    Ok(())
}
