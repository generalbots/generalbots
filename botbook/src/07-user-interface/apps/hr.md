# HR

HR manages employees, internal vacancies and hiring, attendance, time off,
onboarding, performance reviews, goals, payroll, benefits and training at
`/suite/hr/hr.html`. It is a branch-scoped internal app.

## Supported flows

1. **Employee directory** — search and filter employees, open a profile, and
   create or edit employees when the signed-in member has user-management
   permission. Directory viewers see only the redacted directory profile;
   private fields require HR administration.
2. **Recruitment** — add an **internal vacancy** with a title and known
   department. The saved vacancy stays internal (`visibility: internal`); it
   does not invent a public posting, location or candidate count. The pipeline
   overview derives screening/interview/hired counts from stored applications
   and shows an unavailable marker when a stage is unmeasured.
3. **Candidates and applications** — review People referrals/candidates, start
   a vacancy application, view application records and advance a hiring stage
   (`applied` → `screening` → `interview` → `hired`). Invalid stage transitions
   are rejected by `recruitment_stage::can_move`.
4. **Attendance and time off** — review attendance by date and approve or
   reject pending time-off requests.
5. **Onboarding** — list onboarding tasks and mark them done or reopen them.
6. **Performance, goals, payroll, benefits and training** — review cycles,
   save ratings and goals, inspect payroll runs and catalogs.

## Authorization

Internal HR routes (`/api/hr/**`) are wrapped by
`bothr::access::require_hr_access` before any handler opens the database:

- Anonymous callers receive `401`.
- HR administration routes (recruitment, candidates, payroll, onboarding,
  time-off mutations, review cycles and private employee fields) require an
  administrator or the matching privileged permission; ordinary member,
  moderator, bot-owner and service principals receive `403`.
- Employee list/detail `GET` is available to directory-permission holders with
  redacted private fields. A directory viewer cannot read candidates, payroll,
  recruitment or mutate onboarding.
- Public careers routes (`/careers/...` and public application submission) sit
  outside the internal HR middleware and remain reachable without a session.

## Sample data and auditability

The branch sample fixture is synthetic, `example.com`-only and idempotent: five
employees across two departments, one internal vacancy (`Sample Product
Analyst`, engineering), two applications, attendance, a pending time-off
request, a benefit plan, an onboarding task (`Complete onboarding checklist`),
a review cycle with participants and onboarding/hiring goals. Re-running fills
only missing natural-key rows. No real PII, outbound sends, payments, VM starts
or paid model calls are used.

## API contract

| Route | Purpose |
|---|---|
| `GET/POST /api/hr/employees`, `GET/PUT /api/hr/employees/:id` | Employee directory and profiles |
| `GET/POST /api/hr/recruitment`, `POST /api/hr/recruitment/:id/publish|withdraw` | Internal vacancies |
| `GET /api/hr/recruitment/:id/applications` | Stored vacancy applications |
| `POST /api/hr/recruitment/:id/applications/:application_id/stage` | Application stage transition |
| `GET /api/hr/candidates`, `POST /api/hr/candidates/:contact_id` | Candidate review queue |
| `GET /api/hr/attendance`, `GET/POST/PUT /api/hr/time-off` | Attendance and time off |
| `GET/POST /api/hr/onboarding`, `PUT /api/hr/onboarding/:id` | Onboarding tasks |
| `GET/POST /api/hr/reviews`, `/api/hr/goals`, `/api/hr/payroll` | Reviews, goals, payroll |

Public career pages are served under `/careers/:organization` and
`/careers/:organization/:vacancy`.
