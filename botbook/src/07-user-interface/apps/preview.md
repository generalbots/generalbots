# Preview

The Preview surface renders generated PDF, image and text artifacts, keeps a
recent-preview list scoped to the signed-in workspace, and can reopen a newer
artifact version in a separate tab. Live watching continues while reads remain
stable and reports the localized watching status instead of silently claiming
that the artifact is final.

## Sample data

The deterministic preview fixture provides PDF, PNG and text artifacts linked
to the seeded conversation, including `sample-notes.txt` with two versions.
The fixture is branch-scoped, idempotent, and contains no external sends or
paid model calls.
