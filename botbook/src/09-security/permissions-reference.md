# Complete Permissions Reference 🟡 BETA

How General Bots decides whether an HTTP request is allowed, which route lists
and database tables hold that decision, and the permission catalog the tables
are seeded with.

Authority: `botserver/crates/botsecurity-auth/src/` (`auth_api/`,
`rbac_middleware/`), `botserver/src/security/` (`user_role.rs`,
`rbac_role_resolver.rs`, wired in `main_module/server/server_layers.rs`),
`botschema/src/core/rbac_roles_tables.rs`, and the seed migrations
`6.0.4-01-core`, `6.5.41-rbac-api-permissions` and `6.9.4-rbac-billing-store`.

## Table of Contents

- [Three layers, one request](#three-layers-one-request)
- [How one request is decided](#how-one-request-is-decided)
- [How a role is resolved](#how-a-role-is-resolved)
- [RBAC tables](#rbac-tables)
- [Anonymous routes (no session)](#anonymous-routes-no-session)
- [Role-gated routes](#role-gated-routes)
- [Admin-only prefixes: database matrix and code baseline](#admin-only-prefixes-database-matrix-and-code-baseline)
- [Permission Naming Convention](#permission-naming-convention)
- [Quick Reference by Application](#quick-reference-by-application)
- [Administration Permissions](#administration-permissions)
  - [Organization Management](#organization-management)
  - [User Management](#user-management)
  - [Group Management](#group-management)
  - [Role Management](#role-management)
  - [DNS & Domain Management](#dns--domain-management)
- [Compliance Permissions](#compliance-permissions)
- [Security Permissions](#security-permissions)
- [Mail Permissions](#mail-permissions)
- [Calendar Permissions](#calendar-permissions)
- [Drive Permissions](#drive-permissions)
- [Docs Permissions](#docs-permissions)
- [Sheet Permissions](#sheet-permissions)
- [Slides Permissions](#slides-permissions)
- [Meet Permissions](#meet-permissions)
- [Chat Permissions](#chat-permissions)
- [Tasks Permissions](#tasks-permissions)
- [Bot & AI Permissions](#bot--ai-permissions)
  - [Bot Management](#bot-management)
  - [AI Assistant](#ai-assistant)
  - [Knowledge Base](#knowledge-base)
  - [Conversations](#conversations)
- [Analytics & Reporting Permissions](#analytics--reporting-permissions)
- [Monitoring & System Permissions](#monitoring--system-permissions)
- [Paper & Research Permissions](#paper--research-permissions)
- [Integrations Permissions](#integrations-permissions)
- [Automation Permissions](#automation-permissions)
- [Designer Permissions](#designer-permissions)
- [Settings Permissions](#settings-permissions)
- [Role model seeded by the database](#role-model-seeded-by-the-database)
  - [Default groups and group → role seeds](#default-groups-and-group--role-seeds)
- [Querying permissions at runtime](#querying-permissions-at-runtime)
- [Data-handling guards tied to authorisation](#data-handling-guards-tied-to-authorisation)
- [Verification](#verification)
- [See also](#see-also)

## Three layers, one request

| Layer | Question it answers | Implementation |
|---|---|---|
| Authentication | Is there a credential, and whose? | `security/auth` middleware, `auth_api/` providers |
| Route table | anonymous, any authenticated user, or a named role? | `rbac_middleware/routes_{public,user,admin}.rs`, assembled by `build_default_route_permissions()` (`rbac_middleware/mod.rs:62-71`) |
| Permission catalog | which permissions does a role grant in the database? | `rbac_permissions`, `rbac_role_permissions`, `rbac_user_roles`, `rbac_group_roles` |

The route table does **not** read the permission catalog. Every entry in
`rbac_middleware/routes_*.rs` passes an empty `required_permission`; the only
enforcement field in production use is `required_roles`. Consequences:

- Granting `drive.write` in Settings does not change who reaches
  `GET /api/files/**`; that prefix is registered as authenticated-only, and the
  handlers enforce per-record rules (owner, share link, tenant scope).
- The catalog is consulted by `GET /api/rbac/my-permissions` and
  `POST /api/rbac/check` (`botsettings/src/rbac/handlers/users/permissions.rs:200,229`),
  by the Settings RBAC screens, and by the LLM api-command catalog for the
  admin-only baseline (below). It never widens HTTP access.

## How one request is decided

Order of layers, outermost first (`main_module/server/server_layers.rs:53-126`):
security headers, trace layer, CORS, panic handler, **authentication**,
**role resolver**, **RBAC route table**, then CSRF, request id and the rate
limiters. The RBAC layer runs after authentication and after
`rbac_role_resolver_middleware`; the header layer is outermost so the 401/403
those layers render still carry the headers.

`RbacManager::check_route_access` (`rbac_middleware/manager.rs:29-138`):

1. `allow_all` (single-user desktop, `no_security=true`) allows everything.
2. A cache hit for `(path, method, user)` returns the cached decision
   (TTL 300 s, default `RbacConfig`, `rbac_middleware/types.rs:70-81`).
3. The route table is scanned **in registration order** and the first matching
   `path_pattern` + method decides. Order matters: specific rules are declared
   before catch-alls (`/api/settings/security/**` before `/api/settings/**`,
   `routes_user/rest_routes.rs:13-31`).
4. `allow_anonymous` permits the request without a session.
5. Otherwise the request must be authenticated; then `required_roles`, if any,
   must intersect the caller's roles; then `required_permission`, if non-empty.
6. Self-service routes under `/api/user/` are allowed for any authenticated
   caller (`manager.rs:109-119`) because the handlers derive the target user
   from the token only.
7. No match → denied (`default_deny: true`), body
   `{"error":"forbidden","message":"No matching route permission found"}`
   (403); an unauthenticated caller gets 401 with
   `{"error":"unauthorized"}` (`rbac_middleware/middleware.rs:73-103`).

Every denial is appended to the tamper-evident audit chain as
`PermissionDenied` with the actor taken from the server-populated
`AuthenticatedUser` and only a SHA-256 fingerprint of `method path`
(`rbac_middleware/middleware.rs:10-37`,
`botsecurity-core/src/audit/security_decision.rs`); a failed write is logged as
a warning and not retried. Successful decisions are
not written unless `audit_all_decisions` is set, and then only to the debug
log — there is no per-check audit record.

## How a role is resolved

`botserver/src/security/user_role.rs`:

- `resolve_user_role(pool, user_id)` (`:27-63`) loads the user's group ids from
  `rbac_user_groups`; no rows → `user`. It then loads the **active** group names
  and returns `admin` when a name is exactly one of `admin`, `administrator`,
  `superadmin`, `super_admin`, `super-admin`, `super`
  (`rbac_middleware/admin_group.rs:14-32`). A substring such as `notadmin` or
  `admins-in-training` does not qualify.
- A pool error, or a failed group query (`unwrap_or_default`), yields `user` —
  the function fails closed.
- `resolve_user_role_with_email` (`:75-111`) repeats the lookup against the
  canonical `users` row matched by email when the supplied id has no groups.
  This covers cloud JWTs whose numeric `sub` is mapped through
  `UUIDv5("zitadel:{sub}")` (`:17-25`) and rows created under an older
  derivation.
- Only `Role::Admin` is ever granted from the database.
  `rbac_role_resolver_middleware` (`security/rbac_role_resolver.rs:23-52`)
  upgrades an authenticated non-admin to `Admin`; it never produces
  `SuperAdmin` or `Moderator`. Routes listed with those roles are therefore
  reachable by a database admin (through the upgrade) or by a principal whose
  token already carries the role.
- The chat session exposes the result to BASIC as `role` / `ROLE`, which is why
  scripts gate admin tools with `IF role = "admin" THEN …`
  (`core/bot/pipeline/system_prompt/mod.rs:115`, `basic/mod.rs:47`).

## RBAC tables

Real `diesel::table!` names in `botschema/src/core/rbac_roles_tables.rs:5-86`:

| Table | Holds |
|---|---|
| `rbac_roles` | role definitions (`name`, `display_name`, `is_system`, `is_active`) |
| `rbac_groups` | groups (`name`, `parent_group_id`, `is_active`) — hierarchy is resolved upward |
| `rbac_permissions` | permission definitions (`name`, `resource_type`, `action`, `category`) |
| `rbac_role_permissions` | role → permission |
| `rbac_user_roles` | user → role (direct assignment) |
| `rbac_user_groups` | user → group |
| `rbac_group_roles` | group → role |
| `rbac_api_permissions` | endpoint prefix → admin-only; created by migration `6.5.41-rbac-api-permissions`, read with raw SQL, **not** modelled in `botschema` |

`rbac_api_permissions` is a deny list for non-admins, not a per-permission
grant table: rows carry `(method, path_pattern, group_name)` and only
`group_name = 'admin'` is read
(`botserver/src/security/user_role.rs:157-171`).

## Anonymous routes (no session)

Registered in `rbac_middleware/routes_public.rs`. Inbound channel webhooks are
anonymous because the provider posts from its own infrastructure and holds no
token; each handler verifies the call itself.

| Pattern | Methods |
|---|---|
| `/api/advisories`, `/api/advisories/{id}` | GET |
| `/api/apps/catalog` | GET |
| `/api/auth`, `/api/auth/me` | GET |
| `/api/auth/login`, `/api/auth/refresh`, `/api/auth/bootstrap` | POST |
| `/api/auth/pair/claim` | POST (consumes a single-use login pairing code; start/status stay authenticated) |
| `/api/bot/config`, `/api/product`, `/api/version`, `/api/weather` | GET |
| `/api/bots/{bot_name}/access` | GET |
| `/api/chat/**` | GET, POST |
| `/api/cloud/auth/login`, `/api/cloud/auth/signup` | POST |
| `/api/cloud/auth/oauth/:provider/start`, `/api/cloud/auth/oauth/:provider/callback` | GET (signed state, browser-bound nonce, PKCE, verified ID token) |
| `/api/cloud/auth/providers` | GET (enabled + usable login providers only) |
| `/api/health`, `/health`, `/healthz` | GET |
| `/api/i18n/**` | GET |
| `/api/instagram/webhook` | GET, POST |
| `/api/integrations/oauth/**` | GET |
| `/api/msteams/messages` | POST |
| `/api/sessions` | POST |
| `/api/ui/tasks/**` | GET |
| `/api/vibe/moa/share/:token` | GET |
| `/forms/**` | POST |
| `/render/**`, `/sandbox/ui/**` | GET |
| `/webhook/telegram`, `/webhook/telegram/{bot_name}` | POST |
| `/webhook/whatsapp/{bot_id}` | GET, POST |
| `/ws`, `/ws/**` | GET |

`/api/cloud/admin/auth-providers/**` is intentionally admitted by RBAC for
authenticated callers and gated inside every handler by the canonical
platform-admin helper (`require_platform_admin` -> root-org/dev admin); tenant
admins receive `403` before any provider metadata is read. `/api/cloud/auth/*`
paths share the strict per-client auth rate-limit bucket. The login device
pairing claim is anonymous because the new device has no session yet; it
consumes a short-lived, single-use code generated from the authenticated
`POST /api/auth/pair/start` page, while `GET /api/auth/pair/status` stays
session-authenticated.

The WhatsApp row was registered for the legacy `/webhook/whatsapp/{bot_id}`
path. The handler the channel actually serves is `/api/whatsapp/webhook`
(`botserver/crates/botwhatsapp/src/lib.rs`), which stays reachable because the
authentication allowlist marks it public, not because of this row.

## Role-gated routes

Registered in `rbac_middleware/routes_admin.rs` and the role-bearing entries of
`routes_user/rest_routes.rs`. Every other registered pattern requires only a
session. The table is enforced in registration order, so a role-bearing rule
must precede any catch-all with the same prefix.

| Pattern | Gated methods | Roles |
|---|---|---|
| `/api/admin/**` | DELETE, GET, POST, PUT | Admin, SuperAdmin |
| `/api/analytics/**` | GET | Admin, Moderator, SuperAdmin |
| `/api/attendant/**` | GET, POST | Admin, Moderator, SuperAdmin |
| `/api/audit/**` | GET | Admin, SuperAdmin |
| `/api/banking/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/billing/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/bots` | POST | Admin, SuperAdmin |
| `/api/bots/{id}` | DELETE, PUT | Admin, SuperAdmin |
| `/api/bots/{id}/**` | DELETE, PUT | Admin, SuperAdmin |
| `/api/cloud/organizations/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/cloud/store/**` | POST | Admin, SuperAdmin |
| `/api/cloud/vouchers/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/directory/**` | DELETE, GET, POST, PUT | Admin, SuperAdmin |
| `/api/erp/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/governance/**` | POST | Admin, SuperAdmin |
| `/api/groups/**` | DELETE, GET, POST, PUT | Admin, SuperAdmin |
| `/api/kyc/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/monitoring/**` | GET | Admin, SuperAdmin |
| `/api/ops/**` | GET, POST | Admin, SuperAdmin |
| `/api/organizations/**` | GET, POST, PUT | Admin, SuperAdmin |
| `/api/os/**` | DELETE, GET, POST, PUT | Admin, SuperAdmin |
| `/api/peer/enable`, `/api/peer/disable` | POST | Admin, SuperAdmin |
| `/api/people/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/products/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/rbac/**` | DELETE, GET, POST, PUT | SuperAdmin |
| `/api/runs/quality` | GET | Admin, SuperAdmin |
| `/api/security/**` | GET, POST, PUT | Admin, SuperAdmin |
| `/api/settings/security/**` | DELETE, GET, POST, PUT | Admin, SuperAdmin |
| `/api/setup/**` | POST | Admin, SuperAdmin |
| `/api/tax/**` | DELETE, POST, PUT | Admin, SuperAdmin |
| `/api/ui/admin/**`, `/api/ui/audit/**`, `/api/ui/monitoring/**`, `/api/ui/security/**` | GET | Admin, SuperAdmin |
| `/api/ui/analytics/**`, `/api/ui/attendant/**` | GET | Admin, Moderator, SuperAdmin |
| `/api/ui/billing/**` | POST, PUT | Admin, SuperAdmin |
| `/api/users` | GET, POST | Admin, SuperAdmin |
| `/api/users/{id}` | DELETE, GET, PUT | Admin, SuperAdmin |
| `/api/users/**` | DELETE, GET, POST, PUT | Admin, SuperAdmin |
| `/groups/**`, `/users/**`, `/scim/v2/**` | DELETE, GET, POST, PUT | Admin, SuperAdmin |

Reads are deliberately not gated on most business prefixes: `/api/billing/**`
GET and `/api/products/**` GET stay open to any authenticated tenant user, and
the same is true for `/api/people/**` GET, `/api/compliance/**`,
`/api/terminal/**`, `/api/desktop/**` and `/api/tickets/**` — for those the
handler enforces scope.

## Admin-only prefixes: database matrix and code baseline

Two independent sources deny state-changing surfaces to non-admins:

1. **Migration `6.5.41-rbac-api-permissions`** seeds `rbac_api_permissions`
   with `('*', prefix, 'admin')` rows for `/api/admin`, `/api/rbac`,
   `/api/security`, `/api/governance`, `/api/files/bots`, `/api/cloud/domains`,
   `/api/directory`, `/api/monitoring` and `/api/dashboards`.
2. **`DEFAULT_DENY_ADMIN_ROUTES`** (`botserver/src/security/user_role.rs:121-137`)
   lists the write prefixes the migration `6.9.4-rbac-billing-store` seeds, so
   the gate holds even on a deployment that has not applied that row: `POST`,
   `PUT` and `DELETE` on `/api/billing`, `/api/products`, `/api/cloud/store`,
   `/api/cloud/vouchers`, `/api/cloud/organizations` and `/api/ui/billing`.

`is_admin_only_endpoint` combines both, fails **closed** on a database error
(`user_role.rs:142-171`), and is used by the LLM api-command catalog so the
model is not offered a command the caller cannot execute
(`core/bot/api_catalog/find_api_entries.rs:9-17`,
`execute_command.rs:21,284`). Reads are excluded on purpose: a GET on those
prefixes remains available to tenant users.

## Permission Naming Convention

All permissions follow the pattern: `resource.action`

- **resource**: The application or feature being accessed
- **action**: The specific operation being performed

Example: `mail.send` = Send emails in the Mail application

These are the `rbac_permissions.name` values seeded by
`botserver/migrations/6.0.4-01-core/up.sql:142-434`, which is the authority for
the catalog: name, display name, description, `resource_type`, `action` and
`category`. `/api/rbac/check` matches against these names. Spellings used
elsewhere in older documentation such as `files:read` or `admin:users` are not
in the catalog and match nothing.

## Quick Reference by Application

| Application | Read | Write | Delete | Share | Admin |
|-------------|------|-------|--------|-------|-------|
| Mail | `mail.read` | `mail.send` | `mail.delete` | `mail.delegate` | `mail.admin` |
| Calendar | `calendar.read` | `calendar.write` | - | `calendar.share` | `calendar.rooms_admin` |
| Drive | `drive.read` | `drive.write` | `drive.delete` | `drive.share` | `drive.admin` |
| Docs | `docs.read` | `docs.write` | - | `docs.share` | `docs.templates_manage` |
| Sheet | `sheet.read` | `sheet.write` | - | `sheet.share` | - |
| Slides | `slides.read` | `slides.write` | - | `slides.share` | - |
| Meet | `meet.join` | `meet.create` | - | - | `meet.admin` |
| Chat | `chat.read` | `chat.write` | `chat.delete` | - | `chat.admin` |
| Tasks | `tasks.read` | `tasks.write` | `tasks.delete` | - | `tasks.projects_manage` |


## Administration Permissions

### Organization Management

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `org.read` | View Organization | View organization settings and information |
| `org.write` | Manage Organization | Modify organization settings |
| `org.delete` | Delete Organization | Delete organization data |
| `org.billing` | Manage Billing | Access billing and subscription management |

### User Management

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `users.read` | View Users | View user profiles and directory |
| `users.create` | Create Users | Create new user accounts |
| `users.write` | Edit Users | Modify user profiles and settings |
| `users.delete` | Delete Users | Delete user accounts |
| `users.password_reset` | Reset Passwords | Reset user passwords |
| `users.mfa_manage` | Manage MFA | Enable/disable multi-factor authentication |
| `users.impersonate` | Impersonate Users | Sign in as another user for troubleshooting |
| `users.export` | Export Users | Export user data and directory |
| `users.import` | Import Users | Bulk import users from CSV/LDAP |

### Group Management

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `groups.read` | View Groups | View groups and memberships |
| `groups.create` | Create Groups | Create new groups |
| `groups.write` | Edit Groups | Modify group settings and membership |
| `groups.delete` | Delete Groups | Delete groups |
| `groups.manage_members` | Manage Members | Add/remove group members |
| `groups.manage_owners` | Manage Owners | Assign group owners |

### Role Management

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `roles.read` | View Roles | View role definitions |
| `roles.create` | Create Roles | Create custom roles |
| `roles.write` | Edit Roles | Modify role permissions |
| `roles.delete` | Delete Roles | Delete custom roles |
| `roles.assign` | Assign Roles | Assign roles to users and groups |

### DNS & Domain Management

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `dns.read` | View DNS | View DNS records and domain settings |
| `dns.write` | Manage DNS | Add/modify DNS records |
| `domains.verify` | Verify Domains | Verify domain ownership |

---

## Compliance Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `audit.read` | View Audit Logs | Access audit and activity logs |
| `audit.export` | Export Audit Logs | Export audit data for compliance |
| `compliance.read` | View Compliance | View compliance dashboard and reports |
| `compliance.write` | Manage Compliance | Configure compliance policies |
| `dlp.read` | View DLP Policies | View data loss prevention rules |
| `dlp.write` | Manage DLP | Create and modify DLP policies |
| `retention.read` | View Retention | View data retention policies |
| `retention.write` | Manage Retention | Configure retention policies |
| `ediscovery.access` | eDiscovery Access | Access eDiscovery tools and holds |

---

## Security Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `security.read` | View Security | View security dashboard and alerts |
| `security.write` | Manage Security | Configure security settings |
| `threats.read` | View Threats | View threat detection and incidents |
| `threats.respond` | Respond to Threats | Take action on security incidents |
| `secrets.read` | View Secrets | View API keys and secrets |
| `secrets.write` | Manage Secrets | Create and rotate secrets |

---

## Mail Permissions

*Equivalent to Outlook / Gmail*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `mail.read` | Read Mail | Read own mailbox and messages |
| `mail.send` | Send Mail | Send emails |
| `mail.delete` | Delete Mail | Delete emails |
| `mail.organize` | Organize Mail | Create folders, apply labels, set rules |
| `mail.delegate` | Mail Delegation | Grant mailbox access to others |
| `mail.shared_read` | Read Shared Mailbox | Access shared mailboxes |
| `mail.shared_send` | Send from Shared | Send as shared mailbox |
| `mail.admin` | Mail Admin | Administer mail settings globally |
| `mail.rules_global` | Global Mail Rules | Create organization-wide mail rules |
| `mail.signatures_global` | Global Signatures | Manage organization email signatures |
| `mail.distribution_lists` | Distribution Lists | Manage distribution lists |
| `mail.encryption` | Mail Encryption | Send encrypted messages |
| `mail.archive` | Mail Archive | Access mail archive |

---

## Calendar Permissions

*Equivalent to Outlook Calendar / Google Calendar*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `calendar.read` | View Calendar | View own calendar and events |
| `calendar.write` | Manage Calendar | Create, edit, delete events |
| `calendar.share` | Share Calendar | Share calendar with others |
| `calendar.delegate` | Calendar Delegation | Allow others to manage calendar |
| `calendar.free_busy` | View Free/Busy | View availability of others |
| `calendar.rooms` | Book Rooms | Reserve meeting rooms and resources |
| `calendar.rooms_admin` | Manage Rooms | Administer room resources |
| `calendar.shared_read` | Read Shared Calendars | View shared team calendars |
| `calendar.shared_write` | Edit Shared Calendars | Modify shared team calendars |

---

## Drive Permissions

*Equivalent to OneDrive / SharePoint / Google Drive*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `drive.read` | View Files | View own files and folders |
| `drive.write` | Upload Files | Upload and create files |
| `drive.delete` | Delete Files | Delete own files |
| `drive.share` | Share Files | Share files with others |
| `drive.share_external` | External Sharing | Share files externally |
| `drive.download` | Download Files | Download files locally |
| `drive.sync` | Sync Files | Use desktop sync client |
| `drive.version_history` | Version History | View and restore file versions |
| `drive.shared_read` | Read Shared Drives | Access team shared drives |
| `drive.shared_write` | Write Shared Drives | Modify files in shared drives |
| `drive.shared_admin` | Manage Shared Drives | Administer shared drive settings |
| `drive.trash` | Manage Trash | View and restore deleted items |
| `drive.quota` | View Storage Quota | View storage usage |
| `drive.admin` | Drive Admin | Full administrative access to all drives |

---

## Docs Permissions

*Equivalent to Word Online / Google Docs*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `docs.read` | View Documents | View documents |
| `docs.write` | Edit Documents | Create and edit documents |
| `docs.comment` | Comment on Documents | Add comments and suggestions |
| `docs.share` | Share Documents | Share documents with others |
| `docs.export` | Export Documents | Export to PDF, Word, etc. |
| `docs.templates` | Use Templates | Access document templates |
| `docs.templates_manage` | Manage Templates | Create organization templates |
| `docs.collaborate` | Real-time Collaboration | Co-author documents in real-time |

---

## Sheet Permissions

*Equivalent to Excel Online / Google Sheets*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `sheet.read` | View Spreadsheets | View spreadsheets |
| `sheet.write` | Edit Spreadsheets | Create and edit spreadsheets |
| `sheet.share` | Share Spreadsheets | Share spreadsheets with others |
| `sheet.export` | Export Spreadsheets | Export to Excel, CSV, etc. |
| `sheet.import` | Import Data | Import data from external sources |
| `sheet.macros` | Run Macros | Execute spreadsheet macros |
| `sheet.connections` | Data Connections | Create database connections |
| `sheet.pivot` | Pivot Tables | Create pivot tables and charts |

---

## Slides Permissions

*Equivalent to PowerPoint Online / Google Slides*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `slides.read` | View Presentations | View presentations |
| `slides.write` | Edit Presentations | Create and edit presentations |
| `slides.share` | Share Presentations | Share presentations with others |
| `slides.present` | Present Live | Start live presentations |
| `slides.export` | Export Presentations | Export to PDF, PowerPoint |
| `slides.templates` | Slide Templates | Access presentation templates |

---

## Meet Permissions

*Equivalent to Teams / Zoom / Google Meet*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `meet.join` | Join Meetings | Join video meetings |
| `meet.create` | Create Meetings | Schedule and create meetings |
| `meet.host` | Host Meetings | Full host controls in meetings |
| `meet.record` | Record Meetings | Record meeting sessions |
| `meet.transcript` | Meeting Transcripts | Access meeting transcriptions |
| `meet.screen_share` | Screen Share | Share screen in meetings |
| `meet.breakout` | Breakout Rooms | Create and manage breakout rooms |
| `meet.webinar` | Host Webinars | Host large webinar events |
| `meet.admin` | Meet Admin | Administer meeting settings globally |
| `meet.external` | External Meetings | Meet with external participants |

---

## Chat Permissions

*Equivalent to Teams Chat / Slack / Google Chat*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `chat.read` | Read Messages | Read chat messages |
| `chat.write` | Send Messages | Send chat messages |
| `chat.delete` | Delete Messages | Delete own messages |
| `chat.edit` | Edit Messages | Edit sent messages |
| `chat.files` | Share Files in Chat | Share files in conversations |
| `chat.channels_create` | Create Channels | Create chat channels |
| `chat.channels_manage` | Manage Channels | Manage channel settings |
| `chat.external` | External Chat | Chat with external users |
| `chat.reactions` | Reactions | Add reactions to messages |
| `chat.threads` | Thread Replies | Reply in threads |
| `chat.mentions` | Mentions | Mention users and groups |
| `chat.admin` | Chat Admin | Administer chat settings globally |

---

## Tasks Permissions

*Equivalent to Planner / Asana / Google Tasks*

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `tasks.read` | View Tasks | View own and assigned tasks |
| `tasks.write` | Manage Tasks | Create and edit tasks |
| `tasks.delete` | Delete Tasks | Delete tasks |
| `tasks.assign` | Assign Tasks | Assign tasks to others |
| `tasks.projects_create` | Create Projects | Create task projects/boards |
| `tasks.projects_manage` | Manage Projects | Administer project settings |
| `tasks.time_track` | Time Tracking | Log time against tasks |
| `tasks.reports` | Task Reports | View task analytics and reports |
| `tasks.automation` | Task Automation | Create task automation rules |

---

## Bot & AI Permissions

### Bot Management

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `bots.read` | View Bots | View bot configurations |
| `bots.create` | Create Bots | Create new bots |
| `bots.write` | Edit Bots | Modify bot settings |
| `bots.delete` | Delete Bots | Delete bots |
| `bots.publish` | Publish Bots | Publish bots to channels |
| `bots.channels` | Manage Channels | Configure bot communication channels |

### AI Assistant

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `ai.chat` | AI Chat | Use AI chat assistant |
| `ai.summarize` | AI Summarize | Use AI to summarize content |
| `ai.compose` | AI Compose | Use AI to draft content |
| `ai.translate` | AI Translate | Use AI translation |
| `ai.analyze` | AI Analyze | Use AI for data analysis |
| `ai.advanced` | Advanced AI | Access advanced AI features |

### Knowledge Base

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `kb.read` | View Knowledge Base | Access knowledge base documents |
| `kb.write` | Edit Knowledge Base | Add/edit knowledge base content |
| `kb.admin` | KB Admin | Administer knowledge base settings |

### Conversations

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `conversations.read` | View Conversations | View bot conversations |
| `conversations.write` | Manage Conversations | Intervene in conversations |
| `conversations.transfer` | Transfer Conversations | Transfer to human agent |
| `conversations.history` | Conversation History | Access conversation history |
| `attendant.access` | Attendant Access | Access human attendant queue |
| `attendant.respond` | Attendant Respond | Respond to queued conversations |

---

## Analytics & Reporting Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `analytics.read` | View Analytics | View usage analytics and dashboards |
| `analytics.export` | Export Analytics | Export analytics data |
| `analytics.custom` | Custom Reports | Create custom reports and dashboards |
| `analytics.realtime` | Real-time Analytics | Access real-time analytics |
| `reports.read` | View Reports | Access standard reports |
| `reports.schedule` | Schedule Reports | Schedule automated report delivery |

---

## Monitoring & System Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `monitoring.read` | View Monitoring | View system health and metrics |
| `monitoring.alerts` | Manage Alerts | Configure monitoring alerts |
| `logs.read` | View Logs | Access system and application logs |
| `logs.export` | Export Logs | Export log data |
| `services.read` | View Services | View service status |
| `services.manage` | Manage Services | Start/stop/restart services |
| `resources.read` | View Resources | View resource usage |

---

## Paper & Research Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `paper.read` | View Papers | View AI-generated papers and notes |
| `paper.write` | Create Papers | Create and edit AI-assisted documents |
| `paper.publish` | Publish Papers | Publish papers to knowledge base |
| `research.read` | View Research | Access AI research results |
| `research.create` | Create Research | Start AI research queries |
| `research.deep` | Deep Research | Access deep research features |
| `quicknote.access` | Quick Notes | Access quick note feature |

---

## Integrations Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `sources.read` | View Sources | View configured data sources |
| `sources.create` | Create Sources | Add new data sources |
| `sources.write` | Edit Sources | Modify data source configurations |
| `sources.delete` | Delete Sources | Remove data sources |
| `webhooks.read` | View Webhooks | View webhook configurations |
| `webhooks.write` | Manage Webhooks | Create and edit webhooks |
| `api.access` | API Access | Access REST API endpoints |
| `api.keys` | API Key Management | Create and manage API keys |
| `integrations.read` | View Integrations | View third-party integrations |
| `integrations.write` | Manage Integrations | Configure third-party integrations |
| `mcp.access` | MCP Access | Access Model Context Protocol tools |

---

## Automation Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `autotask.read` | View AutoTasks | View automated task definitions |
| `autotask.create` | Create AutoTasks | Create new automated tasks |
| `autotask.write` | Edit AutoTasks | Modify automated task settings |
| `autotask.delete` | Delete AutoTasks | Remove automated tasks |
| `autotask.execute` | Execute AutoTasks | Run automated tasks manually |
| `autotask.schedule` | Schedule AutoTasks | Schedule task automation |
| `workflows.read` | View Workflows | View workflow definitions |
| `workflows.write` | Manage Workflows | Create and edit workflows |
| `intents.read` | View Intents | View AI intent definitions |
| `intents.write` | Manage Intents | Create and edit intents |

---

## Designer Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `designer.access` | Access Designer | Open visual designer tool |
| `designer.create` | Create Designs | Create new UI designs |
| `designer.edit` | Edit Designs | Modify existing designs |
| `designer.publish` | Publish Designs | Publish designs to production |
| `designer.templates` | Design Templates | Access and create design templates |

---

## Settings Permissions

| Permission | Display Name | Description |
|------------|--------------|-------------|
| `settings.personal` | Personal Settings | Manage own user settings |
| `settings.organization` | Organization Settings | Manage organization settings |
| `settings.security` | Security Settings | Manage security configuration |
| `settings.notifications` | Notification Settings | Manage notification preferences |
| `settings.appearance` | Appearance Settings | Customize appearance and themes |
| `settings.language` | Language Settings | Set language and locale |
| `settings.backup` | Backup Settings | Configure backup and export |

---

## Role model seeded by the database

Migration `6.0.4-01-core/up.sql:105-131` seeds 17 system roles. They are
definitions and permission bundles; whether a user *has* a role is decided by
`rbac_user_roles` (direct) and `rbac_group_roles` (through a group), both read
by the Settings screens and the `/api/rbac/*` endpoints — not by the route
table, which only understands the `Admin` / `SuperAdmin` / `Moderator` names
listed above.

| Role | Seeded permission set |
|---|---|
| `global_admin` | every seeded permission |
| `billing_admin` | `org.read`, `org.billing`, `users.read`, `reports.read`, `analytics.read` |
| `compliance_admin` | `org.read`, `users.read`, `groups.read`, `audit.read`, `audit.export`, `compliance.read`, `compliance.write`, `dlp.read`, `dlp.write`, `retention.read`, `retention.write`, `ediscovery.access`, `analytics.read`, `reports.read`, `logs.read`, `logs.export` |
| `security_admin` | `org.read`, `users.read`, `users.mfa_manage`, `groups.read`, `security.read`, `security.write`, `threats.read`, `threats.respond`, `secrets.read`, `secrets.write`, `audit.read`, `logs.read`, `monitoring.read`, `monitoring.alerts` |
| `user_admin` | `users.read`, `users.create`, `users.write`, `users.delete`, `users.password_reset`, `users.mfa_manage`, `users.export`, `users.import`, `groups.read`, `groups.create`, `groups.write`, `groups.manage_members`, `roles.read`, `roles.assign`, `audit.read` |
| `groups_admin` | `users.read`, `groups.read`, `groups.create`, `groups.write`, `groups.delete`, `groups.manage_members`, `groups.manage_owners` |
| `helpdesk_admin` | `users.read`, `users.password_reset`, `groups.read`, `attendant.access`, `attendant.respond`, `conversations.read` |
| `password_admin` | `users.read`, `users.password_reset` |
| `exchange_admin` | every `mail.*` permission |
| `sharepoint_admin` | every `drive.*` permission |
| `teams_admin` | every `meet.*` and `chat.*` permission |
| `knowledge_admin` | `kb.read`, `kb.write`, `kb.admin`, `docs.read`, `docs.write`, `docs.templates_manage`, `paper.read`, `paper.write`, `paper.publish`, `research.read`, `research.create`, `research.deep` |
| `reports_reader` | `analytics.read`, `reports.read`, `monitoring.read` |
| `power_user` | the `standard_user` set **minus** `calendar.shared_read`, **plus** `ai.advanced`, `ai.analyze`, `analytics.read`, `api.keys`, `autotask.create`, `autotask.execute`, `autotask.read`, `calendar.delegate`, `chat.channels_create`, `designer.access`, `designer.create`, `designer.edit`, `drive.share_external`, `kb.write`, `mail.delegate`, `meet.breakout`, `meet.record`, `meet.transcript`, `research.deep`, `sheet.connections`, `sheet.macros`, `sources.create`, `sources.read`, `tasks.automation`, `tasks.projects_create`, `webhooks.read`, `webhooks.write` |
| `standard_user` | `mail.read/send/delete/organize`, `calendar.read/write/share/free_busy/rooms/shared_read`, `drive.read/write/delete/share/download/sync/version_history/shared_read/shared_write`, `docs.read/write/comment/share/export/templates/collaborate`, `sheet.read/write/share/export/import/pivot`, `slides.read/write/share/present/export/templates`, `meet.join/create/host/screen_share/external`, `chat.read/write/delete/edit/files/reactions/threads/mentions`, `tasks.read/write/delete/assign/time_track`, `ai.chat/summarize/compose/translate`, `kb.read`, `paper.read/write`, `quicknote.access`, `research.read/create`, `settings.personal/notifications/appearance/language`, `api.access` |
| `guest_user` | `mail.read`, `mail.send`, `calendar.read`, `calendar.free_busy`, `drive.read`, `drive.download`, `drive.shared_read`, `docs.read`, `docs.comment`, `meet.join`, `meet.screen_share`, `chat.read`, `chat.write`, `chat.reactions`, `tasks.read`, `settings.personal`, `settings.language` |
| `viewer` | `mail.read`, `calendar.read`, `calendar.free_busy`, `drive.read`, `drive.shared_read`, `docs.read`, `sheet.read`, `slides.read`, `meet.join`, `chat.read`, `tasks.read`, `kb.read`, `analytics.read`, `settings.personal` |

### Default groups and group → role seeds

Twelve groups are seeded (`6.0.4-01-core/up.sql:441-452`): `all_users`,
`executives`, `managers`, `it_department`, `hr_department`, `finance_department`,
`sales_team`, `support_team`, `marketing_team`, `developers`,
`external_contractors`, `guests`. Six group → role assignments follow
(`:663-700`):

| Group | Role |
|---|---|
| `all_users` | `standard_user` |
| `managers` | `reports_reader` |
| `it_department` | `helpdesk_admin`, `reports_reader` |
| `developers` | `power_user` |
| `external_contractors` | `guest_user` |
| `guests` | `guest_user` |

No administrator group is seeded. Admin comes from the directory: a group whose
name is exactly one of the `ADMIN_GROUP_NAMES` list, or a token that already
carries the role.

## Querying permissions at runtime

| Endpoint | Returns |
|---|---|
| `GET /api/rbac/my-permissions` | `user_id`, `direct_roles`, `group_roles`, `groups`, `permissions` — resolved through direct roles, group roles and the group hierarchy (`botsettings/src/rbac/handlers/users/permissions.rs:229-320`) |
| `POST /api/rbac/check` | `{granted, permission, source}` where `source` is `db_role_permission` or `denied` (`:179-227`) |
| `GET /api/rbac/users/{user_id}/permissions` | the same resolution for one user; admin-only in practice because `/api/rbac/**` is a `SuperAdmin` route |

`user_has_db_permission` (`botsettings/src/rbac/utils.rs:34-120`) accepts three
spellings for one grant: the permission name (`drive.read`), the wildcard
`resource:action:*` (`drive:read:*`) and the full alias
`resource:action:name` (`drive:read:drive.read`). Wildcards match on `:` and
`.` (`rbac_middleware/types.rs:34-55`). Group membership is expanded **upward**
through `rbac_groups.parent_group_id`, so a permission granted to a parent
group reaches members of its children (`utils.rs:6-31`).

## Data-handling guards tied to authorisation

| Rule | Mechanism |
|---|---|
| No internal detail in an HTTP error | `log_and_sanitize` → `SafeErrorResponse` (`botsecurity-core/src/error_sanitizer/`) |
| No shell string interpolation | `SafeCommand` (`botsecurity-core/src/command_guard.rs`) |
| No identifier concatenation into SQL | `sanitize_identifier`, `validate_table_name` (`botsecurity-core/src/sql_guard.rs`) |
| Tenant scope on every data app | branch/org scoping in the handlers; regression suite `bottest/tests/integration/tenant_isolation.rs` |
| Secrets | Vault only; `.env` carries `VAULT_*` alone |
| Passwords the platform stores itself (desktop local admin) | Argon2id via the `argon2` crate; see [Password Security](./password-security.md) |

## Verification

```bash
cargo test -p botsecurity-auth              # route table and wildcard matching
cargo test -p bottest --features integration tenant_isolation
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools,audit --bin ops-tools -- prod_readiness --only security-auth --only security-mfa --only security-webhooks
```

## See also

- [RBAC Overview](./rbac-overview.md) — the conceptual model and the Settings screens
- [RBAC Configuration Guide](./rbac-configuration.md) — creating roles, groups and assignments
- [RBAC & Security Design](./rbac-design.md) — why the design is shaped this way
- [Security Policy](./security-policy-admin.md) — the enforced controls and operator obligations
- [Multi-Tenant Data Isolation](./multi-tenant-isolation.md) — `branch_id` scoping rules

## Related

- [Suite manual](../07-user-interface/suite-manual.md) — where permissions become visible
- [Configuration and deployment](../10-configuration-deployment/) — the running stack
- [User authentication](./user-auth.md) — how the role is resolved
