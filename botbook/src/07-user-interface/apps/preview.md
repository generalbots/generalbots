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

## Checking and keeping a report

Preview draws visible PDF pages with the bundled PDF.js viewer. Use Fit or
the zoom controls to read the report. While a file is open, Preview checks
for changes, even when the replacement has the same size. Reopen the file
from Recent previews after a reload to read its current contents.

Download keeps a local copy, Save to Drive writes a copy to your Drive,
and Open requests the original file in a new tab. A recent entry does
not grant access. If the file was removed or you no longer have access
to its conversation, Preview displays the error.
