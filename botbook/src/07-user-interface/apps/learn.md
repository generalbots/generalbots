# Learn

## Browse and resume a course

Open **Learn → Courses** and choose **Start Course** to see the description,
lesson outline and enrollment status. Choose **Enroll** to save your place.
If enrollment fails, the preview stays open and offers **Retry enrollment**.
A course with no lessons shows an empty outline.

Select a lesson to open it. **Mark lesson complete** saves the lesson and
updates progress from the server response. Use **Back to outline** to choose
another lesson. **Continue learning → Resume** opens the current lesson in
the most advanced unfinished enrollment. An empty or failed catalog refresh
hides that shortcut.

Course cards escape API fields and encode course IDs for inline actions.
Lesson-outline buttons carry their lesson IDs as escaped data values.
Each lesson is a keyboard-operable button inside a list item.

## Finish a course and check certifications

Saving a lesson sends `PUT /api/learn/progress/{enrollment_id}`. When the
response confirms all lessons are complete and required quizzes passed, Learn sends
`POST /api/learn/complete/{enrollment_id}`. The server checks enrollment
ownership, lesson completion and quiz scores. The database-backed handler reuses an
existing certificate for the same learner and course.

Learn refreshes **Certifications** after receiving a certificate ID for
that course. If issuance fails, keep the lesson open and choose **Try again**.
This retries the completion request without resubmitting lesson progress.
The retry control belongs to the current lesson view. Reviewing a completed
lesson does not automatically request another certificate.

The database-backed list shows certificates for the signed-in learner in
the selected workspace or for courses without an organization. The in-memory
fallback returns an empty certification list, even after a completion response.

## Read progress and recover from errors

Progress statistics remain unavailable until a valid summary response loads;
actual zero is shown only after that summary loads. The database-backed
summary reports hours, course counts and earned badges. Streak and average
session length may be unavailable. **Unavailable** means Learn lacks
a usable value. An empty badge array means **No badges earned yet**.

Courses, certifications and progress load independently. A failed request
offers a retry in the affected panel. A sign-in prompt indicates an
authentication failure. A permission message means access was denied.

## Quizzes and learning paths

Open **Learning paths** to see the courses in order. Follow the next course
or choose a specific step. Optional steps do not block completion.

From a course outline, start the quiz and answer each question. A timed
attempt keeps its original deadline when you resume it. Submit once and
check the score before starting another attempt. The server enforces the
attempt limit. Finishing all lessons can show 100% while a required quiz
still blocks the certificate.

**Progress** shows earned badges for the signed-in learner. Open
**Certifications** to check the issued certificate after completing the
course. **Creator** does not publish new quizzes.

## Sample courses

**Sample team handoffs** has three lessons and a final quiz. **Sample data privacy** includes
a quiz and **Sample concise writing** gives learners a separate course to
start. The sample learner has an assignment, lesson progress and a prior
certificate. Reapplying the pack preserves existing progress.
