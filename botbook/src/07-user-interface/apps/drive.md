# Drive

## Archive

Drive exposes the active tree and the mirrored branch archive as separate
locations. The archive uses the sibling `{branch}.gbarchive` bucket and keeps
the same relative folder structure as active Drive. `BotDriveLocation::archive_bucket`
and `archive_key_for` provide the resolver used by the archive API.

Moving a file records its original bucket, path, checksum, actor, reason and
optional record link. Restoring a file checks for a newer active copy before
writing it back. Archived files are not listed as active documents.
