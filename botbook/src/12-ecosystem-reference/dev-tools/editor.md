# Editor workspace contract

The Editor supports file opening, editing, search, formatting, and source-control review. The most recent file selection wins while a file read is pending. The most recent changed-file selection also owns the rendered Git diff while its request is pending; stale responses and errors are ignored.

Base64 file downloads are decoded as UTF-8 before they are shown in the editor.
