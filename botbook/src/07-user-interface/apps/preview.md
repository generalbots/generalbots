# Preview 🟢 GA

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/preview-screen.svg" alt="Preview Interface Screen" width="960" height="600"></div></figure>

Preview is the window that renders a file the assistant produced in a
conversation: a PDF, an image, a text or code file, or a document it saved to
the agent workspace. It is opened from chat and other apps rather than browsed
like a file manager, so it has **no standalone launcher entry** (#3378): no
tile, search result or default pin advertises it. Authorized deep links
(`app://preview?path=…`) and the Drive/Chat/Mail file associations still open
it, and closing it returns focus to the caller.

## What it does

| Capability | Detail |
|---|---|
| **Render the artifact** | Loads the path from `/api/agent/vm/file` and shows it in the body |
| **Watch for changes** | Polls every three seconds, stops after three unchanged reads or when the watch limit is reached |
| **Share** | Creates a share link through `/api/agent/drive/share` and copies it |
| **Save to Drive** | Copies the file into a Drive bucket with `/api/files/buckets` |
| **Download** | Saves a copy locally through the shared download helper |
| **Open** | Opens the same bytes in a new browser tab |

The window carries the file name and a live status line (*Up to date*,
*Updated · watching for changes*, *Stopped watching*), so a long-running
generation can be followed without guessing.

## Where it opens from

In Chat, select **Preview** on an image attachment and then **Open in window**.
Previous and Next move through that attachment group. **Recent previews**
returns to an image without reopening the conversation first.

Chat and other apps call `GBPreview.open(conversation, path)` with the
conversation id and the workspace path. The window also accepts deep-link
parameters (`conversation`/`conversation_id` and `path`/`file`) and falls back
to the last artifact the chat session reported. With no path it shows **No file
selected. Open a file from chat.**

## Limits

- Preview displays bytes; it does not edit them. Use [Docs](./docs.md),
  [Sheets](./sheet.md) or [Paper](./paper.md) for collaborative editing.
- Watching stops after 200 polls or three stable reads; reopen the artifact to
  start again.
- Sharing and saving require the conversation and file to still exist in the
  workspace.

## Opening it

Preview is part of the default product profile, and normally opens as a window
from chat rather than from the app menu.

## See Also

- [Explorer](./drive.md) - Files and folders
- [Chat](./chat.md) - Where generated artifacts appear
- [Apps overview](./) - Stability classification for the whole suite
