# #4001 — Vision: reopen a multi-page scan by job ID

vision-scan-heading = Scan document
vision-scan-subtitle = Reopen a multi-page scan by job ID without uploading it again.
vision-scan-choose = Scan document
vision-scan-new = New scan…
vision-scan-new-hint = Uploads the file again and starts a new server job.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP or TIFF up to 32 MB. Multi-page scans run on the server; reopen one by job ID without uploading it again.
vision-scan-reopen-label = Reopen a job by ID
vision-scan-reopen-placeholder = Paste a job ID
vision-scan-reopen = Reopen
vision-scan-retry-status = Retry status
vision-scan-recent-heading = Recent document jobs
vision-scan-status-queued = Queued
vision-scan-status-running = Scanning pages
vision-scan-status-completed = Scan completed
vision-scan-complete-with-failures = Completed with failed pages
vision-scan-status-failed = Scan failed
vision-scan-status-expired = No longer available
vision-scan-status-read-failed = Status unavailable
vision-scan-status-unknown = Not recorded
vision-scan-status-waiting = Waiting for the job
vision-scan-status-submitting = Submitting…
vision-scan-status-submit-failed = Submission failed
vision-scan-status-submit-unknown = Submission not confirmed
vision-scan-status-invalid-id = Invalid job ID
vision-scan-page-status-completed = Text layer
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = Failed
vision-scan-output-text = Text
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {reported} of {total} pages
vision-scan-pages-heading = Pages
vision-scan-page = Page {page}
vision-scan-page-blocks = {count} block(s)
vision-scan-failed-pages = Failed pages: {pages}
vision-scan-total-pages = {count} page(s)
vision-scan-failed-count = {count} failed
vision-scan-no-outputs = No text, Markdown or JSON was returned for this job yet.
vision-scan-copy = Copy
vision-scan-copied = Copied to clipboard
vision-scan-copy-failed = Could not copy the output
vision-scan-job-id = Job {id}
vision-scan-untitled = Document
vision-scan-partial = Some pages failed. The outputs below cover only the pages that succeeded; this document is not complete.
vision-scan-expired = Job {id} is no longer available.
vision-scan-expired-hint = The server keeps a bounded number of document jobs in memory and drops them on restart or when the queue fills. Nothing was reprocessed automatically; choose New scan to upload the document again.
vision-scan-read-failed = The job status could not be read. No new submission was made.
vision-scan-waiting-hint = The submission is still being confirmed. This page keeps checking the job list without uploading the file again.
vision-scan-submit-unknown-hint = The network dropped before the server confirmed the job. It may still be running; Retry status checks the recent jobs without uploading again.
vision-scan-recent-failed = Could not load recent document jobs.
vision-scan-empty = No document scans recorded.
vision-scan-file-type = Choose a PDF or an image (PNG, JPEG, GIF, WEBP, TIFF).
vision-scan-file-size = File too large (max. 32 MB).
vision-scan-file-read-failed = Could not read the file.
vision-scan-reading = Reading the file…
vision-scan-invalid-id = Invalid job ID

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = Recognition for this mode is not available on this server yet. Upload an image to record verifiable evidence and an explicit unsupported result.
vision-analysis-sign-in = Sign in to analyze images.
vision-analysis-forbidden = You do not have permission to analyze images.
vision-analysis-invalid-image = The server could not read this file as a supported image.
vision-analysis-rate-limited = Too many requests. Wait a moment and try again.
vision-history-sign-in = Sign in to view your analysis history.
vision-history-forbidden = You do not have permission to view this analysis history.
vision-review-sign-in = Sign in to reopen this analysis.
vision-review-forbidden = You do not have permission to reopen this analysis.
vision-review-not-found = This analysis run is no longer available.
vision-review-load-failed = Could not reopen this analysis. Check your connection and try again.

# Barcode list labels (#4788)
vision-barcode-list-label = Detected codes
vision-barcode-empty = No barcode found in image
