# Workspace 🟡 PREVIEW - Pages & Blocks

> **Notion-style page editor**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/workspace-screen.svg" alt="Workspace Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Workspace is the Notion-style page editor and knowledge base module in General Bots Suite. Create, organize, and collaborate on documents using flexible block-based editing. Workspace provides a powerful yet intuitive platform for team knowledge management and documentation.

---

## Features

### Pages

Create and organize pages in a hierarchical structure.

When no page is selected, Workspace shows shortcuts for enabled apps that the current user can see. Admin-only and unavailable apps stay out of that list.

| Action | Description |
|--------|-------------|
| **Create Page** | Start new document with title |
| **Nest Pages** | Create sub-pages for organization |
| **Favorite Pages** | Pin important pages for quick access |
| **Move Pages** | Drag a page onto another to nest it, or onto a row's edge to reorder it; **Undo** reverses the last move |
| **Archive Pages** | Move unused pages to archive |

Page titles are trimmed on blur. A blank title is saved and then displayed as
**Untitled** after the server confirms the update; the page tree refreshes on
successful rename, and failed saves keep the current title draft visible.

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
| **Lists** | Bullet, numbered, and checkbox lists |
| **Toggles** | Expandable/collapsible content sections |
| **Code** | Code blocks with syntax highlighting |
| **Callouts** | Highlighted information boxes |
| **Quotes** | Blockquotes for references |
| **Dividers** | Horizontal lines for separation |
| **Images** | Embedded images with captions |
| **Files** | Attached documents and media |

### Search

Full-text search across all workspace content.

| Feature | Description |
|---------|-------------|
| **Quick Search** | Instant search as you type |
| **Advanced Filters** | Search by type, author, date |
| **Highlight Results** | Visual highlighting in search results |
| **Recent Pages** | Quick access to recently edited |

### Templates

Pre-built page templates for common use cases.

| Template | Description |
|----------|-------------|
| **Meeting Notes** | Structured meeting documentation |
| **Project Brief** | Project planning and overview |
| **Weekly Report** | Status update template |
| **Brainstorm** | Idea capture and organization |
| **Documentation** | Technical documentation format |

### Collaboration

Real-time collaboration features for teams.

| Feature | Description |
|---------|-------------|
| **Comments** | Add comments to any block |
| **Mentions** | Tag colleagues with @mentions |
| **Version History** | View and restore previous versions |
| **Page Sharing** | Share pages with specific people |
| **Public Pages** | Publish pages to the web |

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `/` | Open the block menu while editing a page |
| `Esc` | Close the block menu |

These two are the only global key handlers in `workspace-inline.js`. Page
creation, editing and search are pointer actions.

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

Workspace operations are available via REST API:

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/workspace/pages` | GET | List all pages |
| `/api/workspace/pages` | POST | Create new page |
| `/api/workspace/pages/:id` | GET | Get page content |
| `/api/workspace/pages/:id` | PUT | Update page |
| `/api/workspace/pages/:id` | DELETE | Delete page |
| `/api/ui/pages/:id/move` | PUT | Move or reparent a page; returns the new placement plus an undo placement, or `409` on a stale tree |
| `/api/workspace/pages/:id/blocks` | GET | Get page blocks |
| `/api/workspace/pages/:id/blocks` | POST | Add block to page |
| `/api/workspace/pages/:id/favorite` | POST | Toggle favorite |
| `/api/workspace/pages/:id/comments` | GET | Get page comments |
| `/api/workspace/search` | GET | Search workspace |
| `/api/workspace/templates` | GET | List templates |

---

## Related Pages

- [Drive App](./drive.md) — Store and manage files
- [Paper App](./paper.md) — Word processing documents
- [Tasks App](./tasks.md) — Task management
- [Chat App](./chat.md) — AI assistance for content creation
- [Suite Manual](../suite-manual.md) — Full Suite overview
