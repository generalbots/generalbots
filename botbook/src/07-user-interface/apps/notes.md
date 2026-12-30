# Sticky Notes

Sticky Notes stores note content, color, board position, and revision in PostgreSQL. Signed-in users can open their notes from another browser and see the saved server state. The browser keeps a cache and pending edits for offline use; failed writes remain available for retry. When the API is reachable, PostgreSQL remains authoritative.

## Sharing and edits

Notes use the resource permissions system. Owners and users with an editor grant can change note content and personal note state. Viewers and commenters can read shared notes but cannot mutate them. Only the owner can delete a note. Content updates include a version or `expected_updated_at` value. A stale update returns HTTP 409 with the current server note so the client can show the conflict and let the user reload the server copy or retry their draft.

## Personal state

Reminders, pin state, group membership, and board preferences are stored per authenticated user. They do not change the shared note for other users. Reminder times are stored as timestamps with a timezone name; reminders can be set, snoozed, dismissed, completed, cleared, and recovered. Groups and their note membership are personal. Board view, hidden state, and selected group are also personal. Concurrent board preference changes use last-write-wins behavior.

## Legacy data and offline limits

On first authenticated sync, the app submits legacy browser notes and state to `POST /api/notes/import`. The server records an import marker for the user and browser client, and stable note keys make retried note imports idempotent. The browser marks migration complete only after a successful response. Local storage acts as cache and outbox, not permanent authority. Offline edits are retried after the server is reachable; changes from another browser can produce a visible conflict for note content.

The Notes API includes:

- `GET` and `POST /api/notes`, plus `PATCH` and `DELETE /api/notes/:id`
- `GET` and `POST /api/notes/groups`, plus `PATCH`, `PUT`, and `DELETE /api/notes/groups/:id`
- `GET`, `PATCH`, `PUT`, and `POST /api/notes/preferences`
- `GET /api/notes/reminders` and `POST`, `PATCH`, or `DELETE /api/notes/:id/reminder`
- `POST`, `PATCH`, `PUT`, or `DELETE /api/notes/:id/pin`
- `POST`, `PATCH`, `PUT`, or `DELETE /api/notes/:id/group`
- `POST /api/notes/import` (also available as `/api/notes/migrate`)

All API operations require an authenticated session and use the suite's normal request protections. Browser-local state is not shared until it has been imported successfully.

## Workspace boundaries

A board belongs to your account in the active organization and branch.
Sharing a note does not move it to a different branch. Your pins, group
names and reminders stay private. Deleting a note also removes its grants.

After an upgrade, older notes appear automatically when the server can
identify a single owner, organization and active branch. If more than one
workspace could own a record, the server keeps it hidden until an
administrator can establish the correct scope.

If another editor saves first, choose **Use server version** to discard
your draft or **Retry my change** to submit it against the current revision.
After a connection failure, keep the board open and select **Retry** once
the connection returns. A pending edit can be lost if you close the tab.
