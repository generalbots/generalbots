# Workspace

Use **New workspace** to create a shared space, then use the workspace
selector to switch between spaces. Choose **Templates** for a starting
page or use the plus beside a page to create a child. After creation the
dialog closes and the editor opens the new page. Search matches page titles
and block text within the current workspace.

Open **Members** to manage local workspace roles. Reading a page does not
automatically allow changes to its comments. Use **Comments** to add or
resolve a discussion and **Versions** to inspect snapshots before restoring.

When no page is selected, Workspace shows shortcuts for enabled apps along
with Organization Home blocks: policies and handbook links, cited knowledge
base search, recent XRM intelligence, quick actions and pinned folders. These
blocks reuse the launcher visibility and server permission checks; hidden apps,
confidential records and unauthorized content are omitted. Search cites Docs/KB
and Research results without exposing document bodies or confidential items.

New workspaces, and the first workspace created for a branch, receive an
editable **Organization Home** page automatically. Creation is atomic: the
workspace row, owner membership, seeded pages and the returned root page list
are committed together (or rolled back together on failure), so a failed
`POST /api/workspaces` returns a clean error instead of leaving an orphan
workspace row. Workspaces left over from before this fix can be removed with
`DELETE /api/workspaces/:workspace_id` (or repaired by an admin seeding the
Organization Home page). A workspace owner or admin
can create the same page in an existing workspace from the Organization Home
button, or with `POST /api/ui/workspaces/current/org-home` (or
`POST /api/workspaces/:workspace_id/org-home`); non-admin roles receive 403.
`GET /api/ui/workspaces/current/context` reports the caller's workspace role,
whether admin seeding is allowed, the Organization Home page id and the
workspace's default landing. Workspace owners/admins can configure employee and
admin landings for their workspace in Workspace settings or with
`PUT /api/ui/workspaces/current/landing` (or
`PUT /api/workspaces/:workspace_id/landing`); non-admin roles receive 403. The
shell prefers the workspace's role-aware landing and otherwise falls back to
the product file's `suite_default_app` and optional
`suite_default_app_admin` override. Admins can edit the seeded page like any
other workspace page.

## Sample workspace

The demo branch keeps Home and Roadmap alongside a second workspace with
nested pages, blocks, a template, a comment and a saved version. Repeated
setup reuses existing pages. When the demo plan has no seat for a second
account, the workspace owner supplies the sample comment and the fixture
skips the optional editor membership.

The sample boot seed also writes the Organization Home admin fixture for the
Product Workspace: a deterministic `aiworkspace_members` owner row for the
sample admin user, Home page properties `org_home`/`welcome`/`show_on_desktop`,
and workspace settings `default_landing` and `default_landing_admin` both set
to `organization_home` without overwriting edits. Live UAT can therefore open
Workspace as the admin, edit Organization Home, seed it into an existing
workspace, and verify the role-aware admin landing. The offline guard is
`node scripts/tests/issue_4542_org_home_admin_seed_offline.js`.
