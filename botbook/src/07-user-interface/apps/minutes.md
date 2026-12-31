# Minutes

Minutes organizes meeting records, transcripts, attendance, decisions, action
items, signatures, and minute documents. Its meeting links follow the active
workspace and branch. Open a meeting from the upcoming list to review its
details, then use the tabs to move between meetings, transcripts, minutes,
actions, templates, and signatures.

## Workflows

- Schedule a meeting and record attendance.
- In **Transcripts**, choose **Generate draft** on a meeting transcript.
  Minutes copies the transcript into an editable draft and fills in the
  meeting ID. Review the text, add decisions and choose **Save**. This step
  uses the original transcript and makes no model request.
- Create action items with an owner, due date, priority, and notes; mark an
  action complete from the Actions tab.
- Sign and approve a minutes document. Export documents as TXT, Markdown, CSV,
  DOCX, or PDF. Export the transcript list as CSV.
- Meeting-linked Notes and follow-up items can also be captured from Meet.

Form saves report validation and permission errors in the app. If the signed-in
workspace or branch changes while a save is in flight, the old response does
not report success or refresh the newly selected scope. Inline drafts are
stored on the current device and expire after seven days by default.

## Transcripts and sample data

The Transcripts tab lists stored transcript records. A user can add transcript
text through the form. This flow does not itself record or transcribe live
audio; a transcript must already be available or entered by a user.

The deterministic sample fixture is available through the Minutes sample form
endpoint. It creates a branch-scoped meeting, transcript, signed minutes,
template, two actions, two attendance records, and a signature. It uses
synthetic content and is idempotent: repeating the request returns the existing
fixture without creating duplicate rows. The fixture does not start a VM, send
messages, or call a paid model.

## Security and errors

Minutes requests use the authenticated session and CSRF protections for writes.
Meeting, transcript, action, document, and signature records are read and
changed within the active workspace branch. Empty lists are shown as empty
states; rejected saves and failed exports show an error state so users can
retry or correct the request. Malformed or absent CSRF cookie values follow
the regular request failure path instead of leaving a form stuck in a saving
state.
