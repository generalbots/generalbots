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
| **Delete** | Right-click > Delete |

The same **Version history** and **Copy share link** entries exist in the Drive
view of the assistant and in the chat attachment picker, and all three talk to
the same endpoints (`/api/files/versions/list`, `/api/files/versions/restore`,
`/api/files/share-link`). A revision is written automatically every time a file
is overwritten; the newest 20 are kept.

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

### Navigation

- **Breadcrumb**: Click any folder in the path to jump back
- **Sidebar**: Quick access to My Drive, Starred, Recent, Trash
- **Search**: Find files by name or content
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
| `/api/drive/list` | GET | List files |
| `/api/drive/upload` | POST | Upload file |
| `/api/drive/download/:path` | GET | Download file |
| `/api/drive/delete/:path` | DELETE | Delete file |
| `/api/drive/move` | POST | Move/rename file |
| `/api/drive/copy` | POST | Copy file |
| `/api/drive/mkdir` | POST | Create folder |
| `/api/drive/share` | POST | Share file |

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

## Storage Backend

Drive uses OtterIO for object storage:

- **Scalable**: Grows with your needs
- **Redundant**: Data replicated across nodes
- **Fast**: Optimized for small and large files
- **S3 Compatible**: Works with standard S3 tools

Configure storage in `config.csv`:

```csv
key,value
drive-server,http://localhost:9000
drive-bucket,bot-files
drive-quota-gb,10
```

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