# HR 🟡 PREVIEW - Human Resources

> **Employee management & payroll**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/hr-screen.svg" alt="HR Interface Screen" width="960" height="600"></div></figure>

---

## Overview

HR is the human resources management module of General Bots Suite. It manages
the employee directory, internal vacancies and applications, attendance,
performance reviews and goals, payroll, benefits, training, reports, onboarding
tasks and employee timelines. Data is scoped to the caller's branch. Employee
detail, create, update and terminate operations require an HR administrator
(`can_manage` on the directory response).

## Shared window frame

HR uses the same frame as the Assistant. The Employees, Recruitment,
Attendance, Performance, Payroll, Benefits, Training, Reports and Timeline
destinations sit in the left rail, while the review-cycle meta and the refresh
command stay in the header. The rail collapses to 48px and remembers the
choice; below 900px of frame width the same navigation becomes one select.

---

## Features

### Employee Directory

The Employees tab lists the directory from `GET /api/hr/employees` (up to 500
rows per page, `offset` supported). Cards show name, role, department, location
and status. Search matches name and role; the toolbar filters by department
(Engineering, Sales, Marketing, HR, Finance, Operations), status (Active, On
Leave, Terminated) and location (São Paulo, Rio de Janeiro, Remote, New York).

When the API returns `can_manage: true`, cards expose **Edit** and **Terminate**
and the toolbar exposes **Add Employee** and **Export**. Terminate asks for
confirmation and updates the employee with status `terminated`. Export writes a
CSV with columns `name,email,role,department,status`.

**Employee Record Fields:**

| Field | Description |
|-------|-------------|
| **First / Last Name** | Combined and stored as the employee `name` (required) |
| **Email** | Work email address |
| **Role** | Job title |
| **Department** | Engineering, Sales, Marketing, HR, Finance or Operations |
| **Hire Date** | Employment start date (`YYYY-MM-DD`) |
| **Location** | São Paulo, Rio de Janeiro, Remote or New York |
| **Manager** | Manager name |
| **Salary (BRL)** | Optional compensation value; only returned on the detail endpoint |
| **Employment Type** | Full time, Part time, Contractor or Intern |
| **Status** | Active, On Leave or Terminated |

The directory list omits manager and salary; the detail endpoint
(`GET /api/hr/employees/:id`) returns both to an HR administrator. Creating an
employee defaults status to `active`; updating an employee accepts a partial
record and preserves omitted fields.

### Timeline

The Timeline tab has Employee and Manager views with Employee, Department and
Owner filters. The Employee view lists shared commitments chronologically with
due date, status, owner, dependency, completion owner and evidence link; the
Manager view groups the same rows into **Overdue**, **Due soon**,
**Unassigned** and **Upcoming**. Private reviewer notes and recruiting history
are excluded; a linked source that cannot be read is shown as unavailable
rather than completed.

When no server milestones are linked, the timeline proposes **First week
check-in** at 7 days, **30-day check-in** at 30 days and **90-day review** at
90 days from the start date, skipped past weekends and configured holidays.
Proposed milestones are marked as proposals and nothing is marked completed. A
changed start date proposes dates only for future, open milestones, and a
manager handover records the previous owner.

### Recruitment

The Recruitment tab lists internal vacancies with department, visibility
(Internal or Public page), opened date, application count, status (Open or
Closed), and actions to publish/update the public page and view details.

- **Add internal vacancy** — title (up to 200 characters) and department; saved
  as internal until explicitly published.
- **Publish public vacancy** — employer, work arrangement (On-site, Hybrid,
  Remote), employment type (Full time, Part time, Contractor, Intern,
  Temporary), location (required unless Remote), optional application deadline,
  public page language, description and duties.
- **Withdraw public page** — asks for confirmation and closes new applications.
- **Candidates** — two queues: *Imports to review* and *Application records*.
  A review panel can advance a candidate to a vacancy (vacancy and reason
  required), hold, reject or mark unrelated. Advancing starts a stored
  application at `screening`; an existing `received`/`applied` application for
  the same e-mail is moved to `screening`, and the People/XRM contact row is
  left untouched.

**Application pipeline stages:**

| Stage | Label | Description |
|-------|-------|-------------|
| `received` | Applied | Candidate submitted application (alias `applied`) |
| `screening` | Screening | Initial review |
| `interview` | Interview | Interview stage |
| `hired` | Hired | Final stage; no further movement |
| `rejected` | Rejected | Not selected (alias `declined`) |

Pipeline counts are derived from stored `hr_job_applications` rows. The card
grid shows Applied, Screening, Interview and Hired; with no stored applications
Applied is `0` and the remaining cards read **Unavailable**, with an explanatory
note. A stored application row offers **Advance to <stage>** for the next stage
(Applied → Screening → Interview → Hired), **Reject** from any active stage, and
**Reopen** on rejected rows (back to Screening). Hired cannot be rejected or
moved; rejected can be reopened to Screening; a transition to an earlier active
stage is refused with `422`, and an unknown stage such as `offer` is refused
with `400`. There is no Offer stage.

### Attendance and time off

The Attendance tab defaults its date picker to today and lists the day's rows
(Employee, Department, Clock In, Clock Out, Hours, Status = Present), the
present count and a department summary. `GET /api/hr/attendance?date=...` joins
employee name and department, accepts `YYYY-MM-DD` (other formats return `400`)
and returns up to 500 rows. Load failures show an explicit error state; an
unauthorised response shows "HR administrator access required".

Below the attendance table, **Time-off requests** lists employee, type, date
range, reason and status. Pending requests expose **Approve** and **Reject**,
which `PUT` the request status. Creating a request accepts employee id,
`start_date`/`end_date` in `YYYY-MM-DD` (end must not precede start), type
`vacation` (default), `sick`, `personal` or `parental`, and a reason truncated
to 500 characters; status starts as `pending`. Updating accepts only `pending`,
`approved` or `rejected`.

### Performance

The Performance tab shows review cycles (name, date range, completed/total,
status) with **Start new cycle**, the **Goal Completion** grid, and **Review
progress**.

**Goals** — each card shows title, employee, due date, a progress slider
(0–100, step 5) and **Save**. **Add goal** opens a modal requiring a title,
employee and due date (default due date is 90 days ahead) and creates the goal
at 0% completion. The API validates title length up to 200 characters,
completion 0–100, `YYYY-MM-DD` due dates, and that the employee exists in the
branch; updates accept partial fields and return the updated item.

**Review progress** — the roster groups people by **Self-assessment**,
**Manager review**, **Revision requested** and **Completed**. Opening a person
shows dated evidence, employee input, manager feedback, acknowledgement,
agreed follow-ups and finalize/revision actions for the reviewer or HR
administrator.

- Employee input stays a private draft until **Share with the reviewer**;
  manager feedback stays private until **Share feedback with the employee**.
- Both sections accept a **Rating** of **No rating** or 1–5 (`1 / 5` through
  `5 / 5`); an invalid value returns "Rating must be between 1 and 5." Ratings
  are stored as nullable integers with a 1–5 check. There are no named rating
  labels in the UI.
- Saves are versioned: a stale version returns `409` and the UI keeps local
  text; interrupted saves keep the text with a **Resume save** action.
- **Acknowledge receipt** is recorded separately from **Agree** / **Disagree**.
- **Agreed follow-up goals** require a title, owner e-mail and due date; rows
  can be marked **Done** or **Reopen**ed.
- **Request revision** and **Finalize review** are available in Manager review
  to the reviewer or HR administrator; finalizing requires shared manager
  feedback. HR administrators can also edit manager feedback and assign a
  reviewer. Review roster/detail reads and saves are scoped to the caller's
  branch and active cycle.

### Benefits, Onboarding, Payroll, Training and Reports

- **Benefits** lists plans (plan, provider, type, enrolled, monthly cost in BRL,
  status). Below the table, **Onboarding tasks** lists title, employee, due
  date and status (**Pending**/**Done**), with **Mark done** and **Reopen**
  actions. The API also creates tasks with an employee, title (up to 200
  characters) and due date; status updates accept `pending` or `done`.
- **Payroll** lists runs (Period, Employees, Gross, Net, Taxes, Status), hiding
  amounts for draft runs; **Run payroll** posts to the run endpoint.
- **Training & certifications** lists courses with provider, duration, assigned,
  completed and status; **+ Add course** prompts for course, provider and
  duration.
- **Reports** renders headcount by department, terminated count, average open
  days when vacancies exist, and active vs on-leave counts.

The mounted HR API does not expose clock-in/clock-out actions, leave balances,
offer letters, interview scheduling or 360 feedback.

### Sample fixture (library only)

`botserver/crates/bothr/src/fixture.rs` exports an idempotent
`seed_sample_fixture(conn, branch)` helper. It uses reserved `example.com`
contacts and seeds five sample employees across two departments, one internal
vacancy with two applications (Applied and Screening), attendance for three
employees today, a pending time-off request, one benefit plan, one onboarding
task, a `Sample Review Cycle` with five participants across review stages
including ratings, and two goals. Natural keys prevent duplicates on rerun and
existing rows are kept. No mounted HTTP route calls this helper.

---

## Keyboard and focus

| Key | Action |
|-----|--------|
| `Enter` / `Space` on a focused candidate card | Open the candidate review panel |
| `Escape` | Close the selected candidate panel or an open modal |
| `Tab` / `Shift+Tab` | Cycle focus inside an open recruitment modal |

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/hr/dashboard` | GET | Dashboard headcount, leave and requisition snapshot |
| `/api/hr/employees` | GET | List employees (up to 500, `offset` supported) with `can_manage` |
| `/api/hr/employees` | POST | Create employee (HR administrator) |
| `/api/hr/employees/:id` | GET | Employee detail including manager and salary (HR administrator) |
| `/api/hr/employees/:id` | PUT | Update employee, including terminate status (HR administrator) |
| `/api/hr/candidates` | GET | List imported/application candidate review queue |
| `/api/hr/candidates/:contact_id` | POST | Record a candidate review disposition |
| `/api/hr/recruitment` | GET | List internal vacancies and measured pipeline counts |
| `/api/hr/recruitment` | POST | Create internal vacancy |
| `/api/hr/recruitment/:id/publish` | POST | Publish or update the public vacancy page |
| `/api/hr/recruitment/:id/withdraw` | POST | Withdraw the public vacancy page |
| `/api/hr/recruitment/:id/applications` | GET | List stored vacancy applications |
| `/api/hr/recruitment/:id/applications/:application_id/stage` | POST | Move an application to an allowed stage |
| `/careers/:organization` | GET | Public vacancies for an organization |
| `/careers/:organization/:vacancy` | GET | Public vacancy page |
| `/careers/:organization/:vacancy/apply` | POST | Submit a public application |
| `/careers/sitemap.xml`, `/careers/:organization/sitemap.xml` | GET | Public careers sitemaps |
| `/api/hr/attendance` | GET | Attendance rows, optional `date=YYYY-MM-DD` |
| `/api/hr/performance` | GET | Review cycles and goals |
| `/api/hr/goals` | GET | List goals (up to 200, by due date) |
| `/api/hr/goals` | POST | Create goal (`title`, `employee_id`, `due_date`, `completion`) |
| `/api/hr/goals/:id` | PUT | Update goal progress or fields |
| `/api/hr/time-off` | GET | List time-off requests (up to 200) |
| `/api/hr/time-off` | POST | Create pending time-off request |
| `/api/hr/time-off/:id` | PUT | Set request status to `pending`, `approved` or `rejected` |
| `/api/hr/onboarding` | GET | List onboarding tasks (up to 200) |
| `/api/hr/onboarding` | POST | Create pending onboarding task |
| `/api/hr/onboarding/:id` | PUT | Set task status to `pending` or `done` |
| `/api/hr/reviews` | GET | Review cycle roster |
| `/api/hr/reviews/:employee_id` | GET | Person-specific review detail |
| `/api/hr/reviews/:employee_id` | POST | Save employee input or manager feedback section and rating |
| `/api/hr/reviews/:employee_id/actions` | POST | Review action (acknowledge, agree, revise, finalize, follow-up, evidence, reviewer) |
| `/api/hr/payroll` | GET | List payroll runs |
| `/api/hr/payroll/run` | POST | Run payroll |
| `/api/hr/benefits` | GET | List benefit plans |
| `/api/hr/training` | GET | List training courses |
| `/api/hr/training` | POST | Add training course |
| `/api/hr/review-cycles` | GET | List review cycles |
| `/api/hr/review-cycles` | POST | Start review cycle |
| `/api/hr/reports` | GET | HR report metrics |

---

## Related Pages

- [Tickets](./tickets.md) — HR support tickets and requests
- [Analytics](./analytics.md) — HR dashboards and headcount reports
- [Calendar](./calendar.md) — Schedule interviews and meetings
- [Chat](./chat.md) — Discuss HR matters with the bot
