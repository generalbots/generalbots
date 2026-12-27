# Drive 🟢 GA - File Management

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/drive-flow.svg" alt="Drive file flow" width="960" height="524"></div></figure>

> **Your cloud storage workspace**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/drive-screen.svg" alt="Drive Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Drive is your personal cloud storage within General Bots Suite. Upload, organize, and share files with a familiar interface. Built with HTMX for smooth interactions and OtterIO for reliable object storage.

Under the **Default** theme Drive wears the assistant identity: paper and ink surfaces, hairline borders, the orange accent used as a tint for the active view and selections, quiet uppercase column headers and 10–12px controls. Every existing flow — tabs, breadcrumb, upload, grid/list, preview, versions, comments, offline sync — is unchanged.

---

## Features

### Upload Files

**Drag and Drop:**
1. Drag files from your computer
2. Drop anywhere in the file area
3. Upload progress shows automatically

**Click to Upload:**
1. Click **+ New** button
2. Select **Upload Files** or **Upload Folder**
3. Choose files from file picker

### File Operations

| Action | How to Access |
|--------|---------------|
| **Open** | Double-click file |
| **Download** | Right-click > Download |
| **Rename** | Right-click > Rename |
| **Copy** | Right-click > Copy |
| **Move** | Right-click > Move to |
| **Star** | Right-click > Star |
| **Share** | Right-click > Share |
| **Copy share link** | Right-click > Copy share link — creates a revocable public link and copies it to the clipboard |
| **Version history** | Right-click > Version history — lists the saved revisions with their time and size; **Restore** puts one back |
| **Compress to ZIP** | Right-click > Compress to ZIP — builds a `.zip` of the selected file(s)/folder in the current folder |
| **Delete** | Right-click > Delete — moves the item to Trash |

### Trash and restore

**Delete** (or `Delete` on a selection) moves files and folders to Trash and
keeps a row for 30 days. The **Trash** view lists each item with its deletion
date, remaining retention and original location; **Restore** writes the saved
objects back to their original paths and removes the Trash row. It works for a
single file, a folder with children, and an empty folder marker; restoring an
empty folder does not require a file revision snapshot. **Empty Trash** removes
all rows for the current user and reports failures, leaving failed items for a
retry. A failed restore keeps the Trash row so the user can retry.

The same **Version history** and **Copy share link** entries exist in the Drive
view of the assistant and in the chat attachment picker, and all three talk to
the same endpoints (`/api/files/versions/list`, `/api/files/versions/restore`,
`/api/files/share-link`). A revision is written automatically every time a file
is overwritten; the newest 20 are kept.

### Archive bucket (`{branch}.gbarchive`)

Archived files live in the branch sibling `{branch}.gbarchive` bucket with the same relative path (#4545): `{org}.gborg/{branch}.gbai/{bot}.gbdrive/...` mirrors to `{branch}.gbarchive/{branch}.gbai/{bot}.gbdrive/...` (standalone `{bot}.gbai/{bot}.gbdrive/...` to `{bot}.gbarchive/{bot}.gbdrive/...`). The resolver is `BotDriveLocation::archive_bucket`/`archive_key_for` (`botbasic_core/src/utils/key_for.rs`); mirror rules are in `botdrive/src/gbarchive/`.

Endpoints: `GET /api/files/archive/location` (buckets and prefixes), `GET /api/files/archive/list` (separate paginated listing with metadata fields), `POST /api/files/archive/move` (`path`, optional `reason`, `record_link`, `retention_until`, `dry_run`; creates the bucket on demand, verifies SHA-256/size/ETag readback and writes hidden `.gbarchive/` metadata/audit JSON before removing the active object), `POST /api/files/archive/restore` (`409` on an existing active file unless `overwrite: true`) and `GET /api/files/archive/audit`. Moves and restores retarget `xrm_attachments` and `xrm_deals.custom_fields` archive links so records keep resolving. Access requires admin/platform admin, the user-scope owner or a `write` share (tenant membership still enforced). The Drive **Archive** tab lists this bucket separately from active folders; ZIP archive inspection/extraction is a separate feature (#4663).

### View Modes

| Mode | Description |
|------|-------------|
| **Grid** | Large thumbnails with previews |
| **List** | Detailed table with columns |

### Preview

Double-click a file to open the preview window (also available from the
context menu). It always shows the file name, a type badge and the size, with
**Download**, **Copy path** and close (or `Esc`).

| Type | Preview |
|------|---------|
| **CSV / TSV** | Spreadsheet-style table: sticky header, zebra rows, numeric columns right-aligned. The delimiter (`,` `;` tab `\|`) is detected, and quoted commas, quoted line breaks, `""` escapes, CRLF and a BOM are handled. The first 500 rows and 100 columns are shown with a "Showing first N of M" note and **Download full file**; **View raw** shows the plain text. |
| **JSON** | Pretty-printed with keys, strings, numbers and booleans colour-coded. Invalid JSON is reported and the raw text is shown instead of an empty pane. |
| **Code / logs** | Line numbers, colour-coded tokens, **Wrap** and **Copy**. Log levels (`ERROR`, `WARN`, `INFO`) and timestamps are highlighted. |
| **Markdown** | Rendered and sanitized, with **View raw**. |
| **Image / PDF / audio / video** | Native player or embedded viewer. Files that cannot be rendered show an explicit message with a download action. |

Previews follow the active light/dark theme. Files larger than 4 MB are read
partially and the window says so.

#### Format registry and metadata cards (#4661)

Every file opens a preview card, even when its bytes cannot be rendered by the
browser. The card is generated from the versioned shared registry
(`format_registry.v1.json`, schema `gb.drive.format-registry.v1`, 128 formats)
and the same contract is available from `POST`/`GET /api/files/metadata`.
Format identity comes from magic-byte sniffing first; extensions are only a
hint, and a mismatch (for example plain text named `.zip`) is reported as a
suspicious extension/content mismatch.

| Format family | Metadata preview adapter | Full content preview |
|---|---|---|
| Images (`png`, `jpg`, `gif`, `webp`, `bmp`, `svg`, `ico`, `avif`) | Dimensions, bit depth, colour space, animation flag | Native browser image |
| Images (`psd`, `tiff`, `heic/heif`, `cr2`, `nef`, `arw`, `dng`, `raw`, `jp2`) | Dimensions where cheap, colour mode, format version | Not available in the browser — metadata card with Download/Open |
| PDF | Page count, encryption flag, title/author when present | Embedded PDF viewer |
| Office (`docx`, `xlsx`, `xls`, `ods`, `pptx`) | Package entry count/sizes, sheet or slide count, encryption state | Existing server Office preview plus metadata panel |
| Text, code, data and config (`txt`, `md`, `csv`, `tsv`, `json`, `xml`, `yaml`, `toml`, `ini`, `cfg`, `conf`, `html`, `css`, source code, `log`, `env`) | Encoding, line count, JSON/XML validity | Existing text, CSV table, JSON and Markdown renderers |
| Archives (`zip`, `jar`, `war`, `apk`, `epub`, `tar`, `ar`, `deb`, `cpio`) | Entry count, compressed/uncompressed totals, ratio, encryption flag, bounded entry listing, timestamps | Archive listing, folder navigation, **Extract all**, **Extract here**, **Extract to…**, **Extract selected**, per-entry **Preview**, **Download** and **Extract** |
| Archives (`7z`, `rar`, `gz`, `tgz`, `bz2`, `xz`, `zst`, `lz4`, `cab`, `iso`, `rpm`) | Version/header facts, original filename, declared sizes, encryption where detectable, truncation/corruption status | Typed unsupported or codec reason with **Download** — never an empty modal or silent failure |
| Audio/video (browser-native containers) | Duration, codec, sample rate, channels, resolution where cheap | Native audio/video player |
| Audio/video (`mkv`, `avi`, `wmv`, `flv`, `ts`, `aac`) | Codec/container facts | Metadata card with Download/Open |
| Fonts (`ttf`, `otf`, `woff`, `woff2`) | Format version, table count | Metadata card |
| Executables, installers and disk images (`exe`, `dll`, `so`, `dylib`, `msi`, `dmg`, `elf`, `apk`) | Architecture, bitness, PE/ELF/Mach-O/UDIF version, signature presence as metadata only | Metadata card; never executed or run |
| Database (`sqlite`, `db`) | Page size, encoding, SQLite version | Metadata card |
| Email/calendar/contact (`eml`, `msg`, `ics`, `vcf`) | Subject/from/date or event/contact fields, encoding | Text preview where text-safe, else metadata card |
| 3D/CAD (`stl`, `obj`, `glb`, `gltf`, `fbx`, `step`, `dwg`) | Format version, triangle/vertex counts where cheap | Text preview for text formats, else metadata card |
| Unknown/uncatalogued | Format not catalogued, extension, MIME guess, size, SHA-256, detection confidence | Honest no-preview card with Download/Open |

**Limits and safety**

- Metadata extraction is bounded and fail-open: the browser reads at most
  8 MiB for metadata, the server extractor inspects at most the first 8 MiB
  (the existing Drive read resolver still buffers the object for the
  endpoint), archive metadata stops at 2,000 entries and 100 top-level names,
  TAR header scanning stops at 16 MiB, and text metadata reads the first
  1 MiB. Metadata failure never blocks Download/Open; the card falls back to
  generic facts with a **Retry metadata** action.
- Archives are listed from central-directory/TAR/CPIO/ar headers only; the metadata endpoint never decompresses. Executables are inspected from headers only and are never run. HTML/SVG stay escaped text in the preview (scripts never execute). GPS/EXIF location data and embedded secrets are not displayed.
- Archive actions use the shared `/api/files/archive*` service: ZIP/JAR/TAR/AR/DEB/CPIO list and extract; 7z/RAR/CAB/ISO/RPM return `unsupported_format`; gzip/bzip2/xz/zstd/lz4 return `codec_unavailable`; multi-volume archives return `multi_volume_archive`; encrypted archives return `encrypted_archive`. Extraction rejects absolute, Windows/UNC, dot/`..`/empty segments, duplicate or case-colliding names, links, device/special/setuid entries and over-budget ratios before writing. Budgets: 2,000 entries, 32 MiB per entry, 128 MiB total extracted, 64 MiB source/archive, 512-byte names, 200:1 ratio and depth 1.
- **Compress to ZIP** from file/folder context menus and the selection toolbar writes a `.zip` object with relative paths, `keep_both`/`replace`/`fail` collision handling, quota reservation, version snapshot on replace and an audit id. Endpoints: `GET /api/files/archive`, `GET /api/files/archive/entry`, `POST /api/files/archive/extract`, `POST /api/files/archive/extract-entry`, `POST /api/files/archive/compress`, `GET /api/files/archive/formats` (shared route wiring in `api_setup.rs`).
- Explicit metadata status codes: `metadata-ok`, `metadata-partial`,
  `metadata-empty`, `metadata-encrypted`, `metadata-truncated`,
  `metadata-corrupt`, `metadata-not-catalogued`, `metadata-failed`.
- SHA-256 is calculated in the browser when available (files within the
  8 MiB metadata bound) and by the metadata endpoint for every request. The card is a native
  `<details>` panel with labelled facts, keyboard focus support and a single
  column layout down to 360 px.
- Upload allowlists were extended for the safe registry formats (including
  `7z`, `tar`, `tgz`, `psd`, `heic`, `woff2`, `sqlite`, `iso`, `eml`), while
  executables/installers/scripts remain blocked. Formats such as `.7z` and
  `.rar` show metadata and a typed unsupported reason until a safe reader is
  available; encrypted 7z/RAR headers are reported only when detectable.

### Navigation

- **Breadcrumb**: Click any folder in the path to jump back
- **Sidebar**: Quick access to My Drive, Starred, Recent, Trash
- **Search**: Find files and folders by name or file content. Folder markers and
  implied parent folders are returned as folder rows, so a newly created folder
  can be found and opened. Content scanning is bounded (120 files, 4 MiB per
  file, 3 s per read and a 6 s wall-clock budget), so a name search still returns
  promptly when a bucket has many large files. Internal `.trash/` and `.versions/`
  paths are never returned.
- **Large folders**: The first page of direct children renders first; **Load more** fetches the next page using the page cursor. Nested files are not enumerated to paint that first page.

### Starred and Recent

Star files from the context menu (**Add to starred**) and unstar them from the
Starred view. Recent lists the 50 most recently modified files; it reads the
`drive_files` index when that index has entries and otherwise falls back to
listing the bucket directly, so a fresh workspace still shows its files
before indexing completes.

### Labels & Organization

| Label | Icon | Use For |
|-------|------|---------|
| Work | 🔵 | Professional files |
| Personal | 🟢 | Private documents |
| Projects | 🟡 | Project-specific files |
| Custom | 🟣 | Create your own |

### File Sync (Desktop Only)

The desktop app provides bidirectional file synchronization between your local machine and cloud Drive using [rclone](https://rclone.org/).

**Requirements:**
- General Bots desktop app (Tauri)
- rclone installed on your system

**Setup:**
1. Install rclone: `https://rclone.org/install/`
2. Open Drive in the desktop app
3. Click **Settings** → **Sync**
4. Configure your sync folder (default: `~/GeneralBots`)
5. Click **Start Sync**

**Sync Controls:**
Located in the Drive sidebar under "Sync Status"

| Control | Description |
|---------|-------------|
| **Start** | Begin synchronization |
| **Stop** | Stop current sync |
| **Status** | Shows idle, syncing, or error |

**Sync Modes:**

| Mode | Description |
|------|-------------|
| **Push** | Local → Cloud only |
| **Pull** | Cloud → Local only |
| **Bisync** | Bidirectional (default) |

**Note:** Sync features are only available in the desktop app. Web users see an "unavailable" status as sync requires local filesystem access.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `Enter` | Open selected file |
| `Delete` | Move to trash |
| `Ctrl+C` | Copy selected |
| `Ctrl+V` | Paste |
| `Ctrl+X` | Cut selected |
| `Ctrl+A` | Select all |
| `F2` | Rename selected |
| `Ctrl+F` | Search files |
| `Ctrl+U` | Upload files |
| `↑` / `↓` | Navigate files |

---

## Managing Files via Chat

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Upload the quarterly report</p>
      <p>📎 Q4-Report.pdf</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ File uploaded successfully!</p>
      <p>📄 Q4-Report.pdf (2.4 MB)</p>
      <p>📁 Saved to: My Drive</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

### Finding Files

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Find the budget spreadsheet</p>
      <div class="wa-time">14:15</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📁 Found 2 files matching "budget":</p>
      <p>📊 Budget-2025.xlsx (245 KB)</p>
      <p>📊 Budget-Draft.xlsx (180 KB)</p>
      <p>Which one would you like to open?</p>
      <div class="wa-time">14:15</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Open the 2025 one</p>
      <div class="wa-time">14:15</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📊 Opening Budget-2025.xlsx...</p>
      <p>View in Player or download?</p>
      <div class="wa-time">14:15</div>
    </div>
  </div>
</div>

### Sharing Files

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Share the project proposal with Sarah</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ File shared!</p>
      <p>📄 Project-Proposal.pdf</p>
      <p>👤 Shared with: Sarah</p>
      <p>🔗 Link: https://...</p>
      <p>Sarah will receive an email notification.</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Creating Folders

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a folder called "2025 Projects"</p>
      <div class="wa-time">11:20</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Folder created!</p>
      <p>📁 2025 Projects</p>
      <p>📍 Location: My Drive</p>
      <div class="wa-time">11:20</div>
    </div>
  </div>
</div>

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/files/list` | GET | List files (legacy array or paged `{items, next_cursor}`) |
| `/api/files/write` | POST | Upload a file (base64 or raw text) |
| `/api/files/download-binary` | POST | Download a file |
| `/api/files/export` | POST | Download a selection/folder as ZIP |
| `/api/files/createFolder` | POST | Create a folder marker |
| `/api/files/move` | POST | Move or rename a file/folder |
| `/api/files/copy` | POST | Copy or duplicate a file/folder |
| `/api/files/favorite` | GET | List starred files |
| `/api/files/favorite/toggle` | POST | Star/unstar a file |
| `/api/files/shared` | GET | List files shared with the caller |
| `/api/files/share` | POST | Create a person share row |
| `/api/files/share-link` | POST | Mint a revocable public link |
| `/api/files/share-links` | GET | List public links for the caller |
| `/api/files/revoke-link` | POST | Revoke a public link |
| `/api/files/trash` | GET | List trashed items |
| `/api/files/trash/move` | POST | Move a file/folder to Trash |
| `/api/files/trash/restore` | POST | Restore a trashed item |
| `/api/files/trash/empty` | POST | Permanently delete trashed items |
| `/api/files/search` | GET | Search file/folder names and bounded content |
| `/api/files/archive/compress` | POST | Create a ZIP in Drive from a selection |

### Query Parameters

| Parameter | Values | Default |
|-----------|--------|---------|
| `path` | Folder path | `/` |
| `sort` | `name`, `size`, `modified` | `name` |
| `order` | `asc`, `desc` | `asc` |
| `view` | `grid`, `list` | `grid` |
| `filter` | `starred`, `recent`, `trash` | none |

### Response Format

```json
{
    "path": "/Projects/2024",
    "files": [
        {
            "name": "Report.pdf",
            "type": "file",
            "size": 245000,
            "modified": "2024-03-15T10:30:00Z",
            "starred": false,
            "shared": true
        },
        {
            "name": "Documents",
            "type": "folder",
            "modified": "2024-03-14T09:00:00Z",
            "starred": true
        }
    ],
    "storage": {
        "used": 4500000000,
        "total": 10737418240
    }
}
```

---

## File Type Icons

| Type | Extensions | Icon |
|------|------------|------|
| Document | .pdf, .doc, .docx | 📄 |
| Spreadsheet | .xls, .xlsx, .csv | 📊 |
| Presentation | .ppt, .pptx | 📽️ |
| Image | .jpg, .png, .gif, .svg | 🖼️ |
| Video | .mp4, .webm, .mov | 🎬 |
| Audio | .mp3, .wav, .ogg | 🎵 |
| Archive | .zip, .tar, .gz | 📦 |
| Code | .js, .py, .rs, .html | 💻 |
| Folder | - | 📁 |

---

## Sample workspace fixture

The sample tenant/branch seeds deterministic Drive data alongside the fiscal
objects (`faturas/`, `financeiro/`): folders `Projects/`, `Projects/planning/`,
`Reports/` and `Images/`; `Reports/quarterly-summary.pdf`,
`Reports/quarterly-sales.csv` and `Images/sample-chart.png`; a starred CSV, a
shared row for `user@sample.com`, a revocable public link for the PDF, and a
trashed text report ready to restore. The fixture is derived from the tenant,
branch, bot and user ids, scoped to the sample branch, and guarded by
`object_exists`/`ON CONFLICT DO NOTHING`, so rerunning it never duplicates rows
or objects and restoring the trashed file does not put it back.

---

## Storage Backend

Drive uses OtterIO object storage for scalable, redundant, fast, S3-compatible files.
Storage is configured through the installer and OtterIO service settings; `config.csv` is retired (DriveMonitor imports a legacy file once and then ignores it).

---

## Troubleshooting

### Upload Fails

1. Check file size (default limit: 100MB)
2. Verify storage quota isn't exceeded
3. Check network connection
4. Try smaller files or compress first

### Files Not Displaying

1. Refresh the page
2. Check folder path is correct
3. Verify file permissions
4. Clear browser cache

### Sharing Not Working

1. Verify recipient email address
2. Check sharing permissions
3. Ensure file isn't in Trash

---

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Admin vs User Views](../admin-user-views.md) - Permission levels
- [Chat App](./chat.md) - Upload files via chat
- [Player App](./player.md) - View files in Player
- [Storage API](../../08-rest-api-tools/files-api.md) - API reference
