# Database

The Database app provides a schema browser, a read-only SQL console, saved
queries and query history, plus administrator-only row, import and schema
changes. Query and permission failures are shown in the app's localized status
area; a non-administrator is told that writes require an administrator instead
of being shown an unscoped server error.

The app loads tables from the active database scope and keeps saved queries and
history within that same scope. The deterministic sample fixture is safe to
rerun and is available from the SQL console for local MVP verification.
