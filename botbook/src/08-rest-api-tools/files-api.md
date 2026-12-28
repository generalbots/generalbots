# Files API

## Mirrored Drive archive

Archived Drive objects are stored in the branch-sibling `{branch}.gbarchive`
bucket. Their relative path is preserved, so an object under
`Clients/Acme/Proposals/2026/` remains at that path in the archive. The
`BotDriveLocation::archive_bucket` resolver derives the bucket from the
branch, never from an untrusted request value.

The archive surface provides:

- `GET /api/files/archive/location`
- `GET /api/files/archive/list`
- `POST /api/files/archive/move`
- `POST /api/files/archive/restore`
- `GET /api/files/archive/audit`

Move verifies the copied object before removing the active object and records
metadata and an audit event. Restore refuses an active-file conflict unless
the caller explicitly requests overwrite. Archive metadata retains the
original path and record link.
