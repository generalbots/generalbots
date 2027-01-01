# Drive

## Archive

Drive exposes the active tree and the mirrored branch archive as separate
locations. The archive uses the sibling `{branch}.gbarchive` bucket and keeps
the same relative folder structure as active Drive. `BotDriveLocation::archive_bucket`
and `archive_key_for` provide the resolver used by the archive API.

Moving a file records its original bucket, path, checksum, actor, reason and
optional record link. Restoring a file checks for a newer active copy before
writing it back. Archived files are not listed as active documents.

## OOXML uploads

Drive uploads validate Office packages through the shared hostile-file gate:
macros/VBA, encrypted parts, zip bombs, unsafe relationship targets and
arbitrary nested archives are refused. An XLSX or PPTX upload may carry inert
chart workbooks under `xl/embeddings/` or `ppt/embeddings/`; those embedded
`.xlsx` parts are inspected recursively with the same size, macro, XML and
relationship rules without fetching external links. Valid embedded workbooks
are accepted; macro-bearing, oversized, malformed or externally unsafe embedded
objects are refused.

## Create and open compressed files

Select files or a folder, open the selection menu and choose **Compress to ZIP**.
Enter the archive name and destination folder. Choose **Keep both** to preserve
an existing file, **Stop and ask** to handle a collision yourself, or **Replace
existing** to overwrite it. Choose **Compress**, then **Show in Drive** to find
the ZIP. This creates a file in Drive and leaves the originals in place.

Open a supported archive to browse its entries. ZIP, TAR, AR/DEB, CPIO,
single-stream GZ/BZ2/XZ/ZST/LZ4 and TAR.GZ/TBZ2/TXZ/TAR.ZST/TAR.LZ4 are listed
and extracted by the server archive service; single-stream codecs expose one
derived-name entry (for example `notes.txt.gz` → `notes.txt`). Extraction is
bounded by the archive limits (2,000 entries, 32 MiB per entry, 128 MiB total,
200:1 ratio) and rejects traversal, duplicates, links, devices and bombs with
typed reasons. Use **Extract selected** for individual entries or
**Extract all** for the whole archive. **Extract here** uses the current folder.
**Extract to…** lets you choose another destination. For an incomplete or
password-protected archive, obtain a complete, unlocked copy before retrying.
Open Office packages in their document apps. 7z, RAR/RAR5, CAB, ISO and RPM are
reported as typed unsupported formats (encrypted 7z/RAR and multi-volume
archives get explicit reasons); download the original to inspect them locally.

| File type | Information available | Action |
| --- | --- | --- |
| Supported archive (ZIP, TAR, AR/DEB, CPIO) | Entry names, sizes, ratio and metadata | Browse or extract entries |
| Compressed stream or compressed TAR (GZ/BZ2/XZ/ZST/LZ4, TAR.*) | Server-listed entry names/sizes (derived name for single streams) | Browse or extract entries |
| ZIP created in Drive | Name, destination and file size | Open the ZIP in Drive |
| Unsupported, encrypted or multi-volume archive | File details and typed reason | Download the original if authorized |
| Unknown format | File name and available file details | Download or open with a compatible app |

See the [format support matrix](drive-formats.md) for preview options and metadata limits.

## Read-only shares

In **Shared**, choose **Open** to preview a file shared with **Can view**.
Drive uses the shared file's bucket and offers a download from the preview.
The editor action is hidden for read-only grants.

## Sample Office fixtures

The branch `office` sample pack writes nine fixture files into the dedicated
sample user's personal Drive (`user-<user id>` bucket, keys under
`users/<user id>/`): the sample brief, tracker, recap and meeting note plus the
five `GB-COLLAB-*` collaboration documents. The matching `drive_files` rows,
`drive_shares` grants and `drive_starred` row use the same personal bucket and
object keys so the sample user and its synthetic collaborator can list and open
them from My files and Shared. `sampledata enable` skips objects that already
exist, so repeating enable preserves edits, and a failed upload is repaired by
the next enable. `sampledata disable` removes the registered metadata and
ledger rows but retains the uploaded bytes. Fixture bytes are written only for
the dedicated sample branch and sample user.
