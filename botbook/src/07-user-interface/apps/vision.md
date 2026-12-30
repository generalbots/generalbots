# Vision

The Vision app accepts image evidence and presents localized findings, OCR and
layout results with explicit unsupported and failure states. Confidence values
are normalized for display only when they are finite and within the supported
range; out-of-range values are omitted from the evidence percentage.

Malformed findings fall back to valid `results` or `detections` returned by the
same analysis record. Review history remains scoped to the active workspace,
and saving reviewed evidence to Drive uses the normal Drive permission and
error states.

## Reopen a scan

Choose **Scan document** and select the sample invoice PDF. Once processing
finishes, review the page layout. **Recent document jobs** refreshes after
processing, including scans with failed pages. Select a row or enter the job ID
and choose **Reopen** to review the same scan again. The server keeps document jobs in a bounded queue.
A restart or eviction can make an old job unavailable.

For an image, check the file dimensions, type and digest under **Verifiable
evidence**. Evidence that a file arrived does not imply that text or objects
were recognized. **Analysis unavailable** means the service could not run.
**Unsupported** means the requested recognition operation is not implemented.

Image history and layout jobs are scoped to the authenticated workspace.
If no workspace can be resolved, sign in again and select the active branch.
