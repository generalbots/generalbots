# Workspace 🟡 PREVIEW - Pages & Blocks

> **Notion-style page editor**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/workspace-screen.svg" alt="Workspace Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Workspace is the Notion-style page editor and knowledge base module in General Bots Suite. Create, organize, and collaborate on documents using flexible block-based editing. Workspace provides a powerful yet intuitive platform for team knowledge management and documentation.

---

## Features

### Workspaces

Use the sidebar selector to switch between workspaces in the current branch.
**New workspace** creates a workspace scoped to the signed-in branch and makes
it current. The chosen workspace is kept in the `gb_workspace_id` cookie and is
always validated against the caller's branch, so a foreign id falls back to the
branch's first workspace.

### Pages

Create and organize pages in a hierarchical structure.

| Action | Description |
|--------|-------------|
| **Create Page** | Start a new document with title |
| **Add Subpage** | Create a nested child page from the `+` action on any page row |
| **Nest Pages** | Child pages render inside the tree; drag a page onto another to nest it, or onto a row's edge to reorder it; **Undo** reverses the last move |
| **Favorite Pages** | Pin important pages for quick access |
| **Trash and Restore** | Move pages to Trash and restore them from the Trash modal |

### Moving pages

Dragging a row in the page tree moves that page and its subtree. Dropping on
the middle of a row nests the page under it; dropping on the top or bottom edge
reorders it among the same siblings; dropping on empty space in the tree moves
it to the top level. The page editor's pending block save is flushed before the
move, and the move writes only the parent and position columns, so block content
is never overwritten. The server refuses a move into the page itself or one of
its descendants, and returns `409 Conflict` when the tree changed since the
caller rendered it. The **Undo** button in the page header reverses the last
move through the same endpoint.

### Blocks

Flexible content blocks for rich document creation.

| Block Type | Description |
|------------|-------------|
| **Text** | Paragraph text with formatting |
| **Headings** | H1, H2, H3 headings for structure |
| **Lists** | Bullet, numbered, checkbox and to-do lists |
| **Toggles** | Expandable/collapsible content sections |
| **Code** | Code blocks with syntax highlighting |
| **Callouts** | Highlighted information boxes |
| **Quotes** | Blockquotes for references |
| **Dividers** | Horizontal lines for separation |
| **Images** | Embedded images with captions |
| **Files** | Attached documents and media |

Editable text blocks save on blur and after debounce. Press `/` or open the
command menu to append a block; press **Enter** to add a paragraph below the
current block and **Backspace** in an empty block to remove it.

### Search

Instant search across page titles and block text in the current workspace.

| Feature | Description |
|---------|-------------|
| **Quick Search** | Search as you type; titles and block contents match |
| **Snippets** | Matching content shows a surrounding text snippet |
| **Recent Pages** | Quick access to recently opened pages |
| **Favorites** | Starred pages stay at the top of the sidebar |

### Templates

Templates create a new page with pre-filled blocks. System templates ship with
the app (**Meeting notes**, **Project brief**), and branch templates stored in
`aiworkspace_templates` appear in the same modal. Creating from a template keeps
a `template_id` reference on the page.

### Collaboration

Collaboration features for teams, backed by the workspace tables.

| Feature | Description |
|---------|-------------|
| **Members** | The members panel lists workspace members; owners/admins add members by user id with a viewer, commenter, editor or admin role and remove members |
| **Comments** | Add comments to a page from the **Comments** button, resolve/reopen threads and delete comments |
| **Version History** | Edits and restores record page versions; the **Versions** button lists snapshots and restores one into a new version |
| **Page Sharing** | Page permissions use `is_public` / `public_edit` plus `aiworkspace_page_permissions` rows |
| **Permissions** | Workspace roles gate edits, comments, member management and restore; denials return 403 with a localized message |

### Sample data

The sample tenant fixture seeds two workspaces (keeping the welcome **Home**
page in Product Workspace), a nested page tree with blocks in Team Workspace,
an owner/editor member set, a page version, a comment, a branch template and a
page permission row. The fixture is deterministic, branch-scoped and
conflict-guarded so rerunning it does not duplicate rows or overwrite edits.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `/` | Open the block command menu while editing a page |
| `Esc` | Close the block menu or modal |
| `Enter` | Add a paragraph below the current block |
| `Backspace` | Remove an empty block when more than one exists |

The tree, search box, comments and versions actions use pointer controls.

---

## Workspace via Chat

### Creating a New Page

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a new page: Product Roadmap Q3</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Page created:</p>
      <p>📄 Product Roadmap Q3</p>
      <p>📁 Location: Workspace root</p>
      <p>✏️ Ready for editing</p>
      <p>Would you like to add content or use a template?</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Searching for Content

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Search for roadmap</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🔍 Search results for "roadmap" (3 found):</p>
      <p>📄 Product Roadmap Q3 - Edited 2 hours ago</p>
      <p>📄 Engineering Roadmap 2024 - Edited yesterday</p>
      <p>📄 Marketing Roadmap - Edited 3 days ago</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
</div>

---

## API Reference

Workspace operations are available via REST API (all branch-scoped and authenticated):

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/workspaces` | GET, POST | List or create workspaces |
| `/api/workspaces/:workspace_id` | GET, PUT, DELETE | Read, update or delete a workspace |
| `/api/workspaces/:workspace_id/pages` | GET, POST | List page tree or create a page |
| `/api/workspaces/:workspace_id/members` | POST | Add a member |
| `/api/workspaces/:workspace_id/members/:user_id` | DELETE | Remove a member |
| `/api/workspaces/:workspace_id/search` | GET | Search page titles and content |
| `/api/pages/:page_id` | GET, PUT, DELETE | Read, update or delete a page |
| `/api/pages/:page_id/comments` | GET, POST | List or add page comments |
| `/api/pages/:page_id/comments/:comment_id` | DELETE | Delete a comment |
| `/api/pages/:page_id/comments/:comment_id/resolve` | PUT | Resolve or reopen a comment |
| `/api/pages/:page_id/versions` | GET | List page versions |
| `/api/pages/:page_id/versions/:version_id/restore` | POST | Restore a version |
| `/api/ui/pages/:page_id/editor` | GET, PUT | Load or save title, blocks, favorite and trash state |
| `/api/ui/pages/:page_id/move` | PUT | Move or reparent a page; returns the new placement plus an undo placement, or `409` on a stale tree |

The suite shell also uses the `/api/ui/workspaces/current/*` fragments for the
page tree, search, switcher, templates, trash, members and invite modal.

---

## Related Pages

- [Drive App](./drive.md) — Store and manage files
- [Paper App](./paper.md) — Word processing documents
- [Tasks App](./tasks.md) — Task management
- [Chat App](./chat.md) — AI assistance for content creation
- [Suite Manual](../suite-manual.md) — Full Suite overview