# Learn 🟡 PREVIEW - E-Learning

> **Courses, certifications & progress**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/learn-screen.svg" alt="Learn Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Learn is the e-learning and training module in General Bots Suite. Create, deliver, and track courses, certifications, and learning progress. Learn provides a comprehensive platform for organizational training and professional development.

---

## Features

### Courses

Create and manage learning courses with multimedia content.

Lesson-outline buttons carry their lesson IDs as escaped data values; a
delegated click handler opens the selected lesson without embedding API data
inside executable markup.

| Action | Description |
|--------|-------------|
| **Create Course** | Define course with title, description, and objectives |
| **Enroll Users** | Register users for courses |
| **Track Progress** | Monitor completion status and scores |
| **Add Modules** | Organize content into lessons and sections |
| **Set Prerequisites** | Define required courses before enrollment |

### Loading and empty states

The course, certification and badge grids use the shared suite state renderer. A request in flight shows skeletons announced as a status region; an empty catalog names what is missing; a denied request shows a permission message with **Try again**; retrying repeats only the failed request.

### Certifications

Track professional certifications and credentials.

| Action | Description |
|--------|-------------|
| **Create Certification** | Define certification requirements and criteria |
| **Issue Certificates** | Award certificates upon completion |
| **Track Expiration** | Monitor certification renewal dates |
| **Verify Credentials** | Validate certification authenticity |
| **Export Certificates** | Download PDF certificates |

### Course Creator

Create lesson drafts and publish learning content.

| Feature | Description |
|---------|-------------|
| **Lesson Builder** | Create lessons with text, images, and video |
| **Quiz Creator** | Not available yet. The console blocks saving or publishing a quiz draft because question editing, scoring and attempts are not implemented. |
| **Assignment Builder** | Create practical exercises and projects |
| **Content Library** | Reusable templates and media assets |
| **Preview Mode** | Test courses before publishing |

### Progress Tracking

Monitor learning progress with statistics and gamification.

Hours learned and course counts display **Unavailable** until the progress
endpoint returns a valid summary; an actual zero is shown only after that
summary loads. A failed or malformed response does not appear as an empty
learning history.

| Metric | Description |
|--------|-------------|
| **Completion Rate** | Completed lessons divided by the course outline — the server computes it, the browser cannot send a percentage |
| **Resume** | The console reopens the exact lesson the learner last opened, not the first lesson of the course |
| **Time Spent** | Hours from the duration of lessons marked complete |
| **Scores** | Quiz and assessment results are not available in the console yet. |
| **Streaks** | Consecutive days of learning activity |
| **Badges** | Achievement badges earned |
| **Leaderboard** | Top performers ranking |

A course finishes only after every lesson in its outline is complete; the
`complete` endpoint rejects an incomplete enrollment.

### Learning Paths

Create structured learning journeys for role-based training.

| Feature | Description |
|---------|-------------|
| **Define Path** | Sequence courses for specific roles |
| **Set Requirements** | Mandatory vs optional courses |
| **Track Enrollment** | Monitor path completion |
| **Generate Reports** | Team and individual progress reports |

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | Create new course |
| `E` | Edit selected course |
| `S` | Start learning |
| `P` | View progress |
| `F` | Focus search |
| `/` | Focus search |
| `?` | Show shortcuts |

---

## Learn via Chat

### Showing My Courses

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show my courses</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📚 Your Courses (3 active):</p>
      <p>✅ Python Fundamentals - Complete (100%)</p>
      <p>🔄 Data Analysis with Pandas - In Progress (65%)</p>
      <p>⏳ Machine Learning Basics - Not Started</p>
      <p>📊 Overall Progress: 55%</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Checking Certifications

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>What certifications do I have?</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🏆 Your Certifications (2 active):</p>
      <p>✅ Python Developer - Issued: Jan 2024, Expires: Jan 2026</p>
      <p>✅ Data Analyst - Issued: Mar 2024, Expires: Mar 2026</p>
      <p>⏰ Upcoming: Machine Learning Engineer (Dec 2024)</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
</div>

---

## API Reference

Learn operations are available via REST API:

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/learn/courses` | GET | List courses with the caller's enrollment, outline, completed lessons and resume lesson |
| `/api/learn/courses` | POST | Create a course draft |
| `/api/learn/courses/:id/publish` | POST | Publish a course |
| `/api/learn/courses/:id/enroll` | POST | Enroll the authenticated learner (idempotent) |
| `/api/learn/progress` | GET | Hours, completed and in-progress course counts |
| `/api/learn/progress/:enrollment_id` | PUT | Open (`completed: false`) or finish (`completed: true`) one lesson |
| `/api/learn/complete/:enrollment_id` | POST | Finish a course after every lesson is complete |
| `/api/learn/certifications` | GET | List certifications for the authenticated learner |
| `/api/learn/certificates/verify` | GET | Verify a certificate by code |

---

## Related Pages

- [Tasks App](./tasks.md) — Complete learning-related tasks
- [Goals App](./goals.md) — Align learning with development objectives
- [Analytics App](./analytics.md) — Training analytics and reports
- [Drive App](./drive.md) — Store course materials and certificates
- [Suite Manual](../suite-manual.md) — Full Suite overview
