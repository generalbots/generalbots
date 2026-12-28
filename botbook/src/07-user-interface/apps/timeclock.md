# Time Clock

The Time Clock app provides branch-scoped punches, workday records, overtime
requests and period reports through the existing Suite route
`/suite/timeclock/timeclock.html`.

The sample-data pack owns an idempotent Time Clock fixture. It derives two
synthetic employees, today and last-week punch histories, pending and approved
overtime, schedules, an overtime rule and a report from the sample branch UUID.
The app-owned fixture is safe to rerun and never uses real identities or sends
external messages. The sample actor receives one verified employee link so the
workday allocation view can be exercised without weakening authorization.

Primary routes include:

- `GET /api/hr/employees`
- `POST /api/timeclock/clock`
- `GET /api/timeclock/events`
- `GET /api/timeclock/records`
- `GET /api/timeclock/overtime`
- `POST /api/timeclock/forms/overtime`
- `GET|POST /api/timeclock/reports`

Live acceptance covers clock-in/out/break transitions, the workday timeline,
overtime request/approval and report generation with Alice and Bob in the
Lightpanda UAT environment.
