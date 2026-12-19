# Git API 🟡 BETA

> **Source control for one Vibe project workspace: status, diff, commit, push,
> pull, tree, branches and log.** Nine routes, all registered in
> `botserver/crates/botgit/src/routes.rs:9-19`; the handlers are
> `botgit/src/handlers.rs` and the path guard is `botgit/src/path_guard.rs`.

The family is mounted only with the `git` feature
(`botserver/src/main_module/routes/feature_merge_office/sub_routes.rs:59-63`).
`botsecurity-auth` registers `/api/git/**` for GET, POST, PUT and DELETE with an
empty role list (`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs:137-140`),
so any authenticated user passes. No handler checks a role, a bot or an
organization: the only boundary is the workspace root described below. PUT and
DELETE are catalogued but no such route exists.

## Generated reference

[api-git](./generated/api-git.md) lists 17 rows for these nine routes. The
generator adds a verb for every method it cannot see the route register (GET and
POST for each path) and prints the wildcard segment of `/api/git/branch/*name`
as `:param`. The rows marked `Inventory: yes` are the real routes; the `no` rows
and the `:param` spelling are generator artefacts. The table here is the
inventory.

## Choosing the repository

No route takes a path. The target is always `git -C <resolved repo>`, and the
resolved repo is derived from the request's project name
(`path_guard.rs::resolve_repo`):

| Input | Result |
|---|---|
| no `repo` parameter | Error: `no project repository selected`. |
| `repo=<project>` that passes validation and resolves to a `.git` checkout under the workspace root | `{VIBE_WORKSPACE_ROOT}/{workspace_slug(project)}` |
| `repo=` absolute, containing `/`, `\`, `..`, NUL or a control character, longer than 128 bytes, or the joined directory has no `.git` | Error: the request is rejected/`repository unavailable`; it is **never replayed against another checkout**. |

`VIBE_WORKSPACE_ROOT` is `{stack}/data/vibe-workspaces`
(`path_guard.rs::vibe_workspace_root`), the same directory the Vibe agent
edits. The project name is normalized with the canonical workspace slug
(lowercase ASCII, separators collapsed to one dash, max 32 source chars, `app`
fallback) so Source Control resolves the same directory as the editor and
agent. Nothing in this crate creates a default checkout; an unavailable
repository or failed status query is reported distinctly from a clean one.
The UI disables Git mutations while project context is incomplete.

`repo` is a **query parameter** (`?repo=`) on every route except commit, which
reads it from the JSON body (`CommitRequest.repo`, `handlers.rs:45-53`).

## Route inventory

| Method | Path | Success body |
|---|---|---|
| GET | `/api/git/status` | `{repo, branch, files[]}` |
| GET | `/api/git/diff/:file` | `{file, diff}` |
| GET | `/api/git/tree` | `{entries[]}` |
| GET | `/api/git/branches` | `{branches[]}` |
| GET | `/api/git/log` | `{repo, commits[]}` |
| POST | `/api/git/commit` | `{add, status, output \| error}` |
| POST | `/api/git/push` | `{status, message}` or `{status, error}` |
| POST | `/api/git/pull` | `{status, output}` or `{status, error}` |
| POST | `/api/git/branch/*name` | `{status, branch, output}` or `{status, error}` |

## Status — `GET /api/git/status`

Runs `git rev-parse --abbrev-ref HEAD` and `git status --porcelain=v1`
(`handlers.rs:100-138`). The branch is `null` when `rev-parse` fails.

| Field | Type | Note |
|---|---|---|
| `repo` | string | The resolved directory. |
| `branch` | string \| null | Current branch name. |
| `files[].file` | string | Path relative to the repo root, as git printed it. |
| `files[].status` | string | One of the six values below. |

| `status` | Porcelain code |
|---|---|
| `modified` | ` M`, `M `, `MM` |
| `untracked` | `??` |
| `added` | starts with `A` |
| `deleted` | `D` or ` D` |
| `renamed` | starts with `R` |
| `changed` | anything else |

There is no staged/unstaged split, no ahead/behind count and no conflict list:
`handlers.rs:114-132` maps the two porcelain columns to one label.

## Diff — `GET /api/git/diff/:file`

`file` is a pathspec. It is trimmed, must be relative (no leading `/`, `\`,
drive letter), must not contain `..`, NUL or a control character
(`path_guard.rs:91-119`) and must resolve inside the repo
(`ensure_git_path_contained`). A rejected path answers `400` with an empty body.

The diff is `git diff HEAD -- <file>`; when that command fails the handler
retries `git diff --cached -- <file>` and otherwise answers an empty string
(`handlers.rs:151-159`). The answer is `{file, diff}` only — no addition or
deletion counts, no `binary` flag, and no `from`/`to`/`staged` parameters.

## Tree — `GET /api/git/tree`

`?path=` selects a directory (empty or absent = repository root). The path
follows the same validation; the answer is one flat list of the **direct**
children of that directory, each with a per-file status letter
(`handlers.rs:314-404`).

| Field | Type | Note |
|---|---|---|
| `entries[].path` | string | Repo-relative path. |
| `entries[].is_dir` | boolean | Directories come first. |
| `entries[].status` | string | `M`, `U` (untracked), `A`, `D`, `R`, or `""` for unchanged and for every directory. |

Entries are built from `git ls-files --cached --others --exclude-standard -z`
plus the porcelain status map; deleted files, which `ls-files` no longer
returns, are re-added from the status map (`handlers.rs:389-401`). There is no
recursion and no pagination.

## Branches and branch switching

`GET /api/git/branches` runs `git branch --format=%(refname:short)` and answers
`{branches: [{name, current}]}` (`handlers.rs:234-258`). Only local branches:
no remotes, no upstream, no ahead/behind.

`POST /api/git/branch/*name` validates the name (non-empty, no leading `-`, no
control characters, at most 128 bytes — `path_guard.rs:125-137`), then runs
`git checkout <name>` when `refs/heads/<name>` already exists and
`git checkout -B <name>` when it does not (`handlers.rs:260-281`). There is no
`from`, `checkout` or `force` field: the branch is always created from the
current `HEAD` and always switched to. `-B` resets an existing branch, but that
path is only reached for a name the `rev-parse --verify` did not find.

The wildcard segment accepts a slash, so `feature/x` works; the dialog sends the
name `encodeURIComponent`-encoded.

## Log — `GET /api/git/log`

`git log -20 --pretty=format:%H%x00%s%x00%an%x00%ad --date=short`
(`handlers.rs:288-291`). The window is fixed at 20 commits.

| Field | Type |
|---|---|
| `repo` | string |
| `commits[].hash` | string, full hash |
| `commits[].message` | string, subject only |
| `commits[].author` | string, author name |
| `commits[].date` | string, `YYYY-MM-DD` |

There is no `count`, `branch`, `since` or `author` parameter, and no short hash
or diffstat per commit.

## Commit — `POST /api/git/commit`

Body (`handlers.rs:45-53`):

| Field | Type | Required | Effect |
|---|---|---|---|
| `message` | string | yes (empty is allowed) | Commit subject. Blank or whitespace-only becomes `wip`. |
| `files` | string[] | no | Pathspecs to stage. Every entry passes the same path validation as the diff; a rejected entry answers `400`. |
| `repo` | string | no | Repository, resolved as above. |

With `files` empty the handler runs `git add -A`; otherwise `git add -- <files>`
(`handlers.rs:179-185`). There is no `all` or `amend` field — an unknown field is
ignored by serde, so sending `all: true` does nothing. The commit is made with
the fixed identity `Vibe Agent <vibe@gbo.local>`, because project workspaces
have no git identity configured (`handlers.rs:193-208`).

The answer is a flat object, not an envelope: `add` holds the staging command's
output (git prints nothing on success), and `status` is `"success"` with
`output`, or `"failure"` with `error`. The HTTP status is `200` in both cases.

## Push and pull

`POST /api/git/push` runs `git push origin HEAD` (`handlers.rs:222-232`) and
ignores the body entirely: there is no `remote`, `branch` or `force`. Answers
`{status: "success", message: "Pushed to origin/HEAD"}` or
`{status: "failure", error}`.

`POST /api/git/pull` runs `git pull --ff-only origin` (`handlers.rs:408-418`),
fast-forward only so a diverged checkout fails instead of merging. Answers
`{status: "success", output}` where `output` is git's stdout, or
`{status: "failure", error}`.

## Error shape

| Case | Answer |
|---|---|
| Path, tree path or commit pathspec rejected | `400`, empty body |
| Branch name rejected | `400`, empty body |
| Repo not resolved | `status`/`log` answer `200` with a non-empty `error` field and empty collection; mutation routes answer `200` with `{"success": false, "status": "failure", "error": ...}`. |
| Any git command fails | `200` with `{"status": "failure", "error": "<git stderr>"}` for push, pull and branch; `status`/`branches`/`log` return the empty collection instead. |
| Commit fails | `200` with `{"add": "<git output>", "status": "failure", "error": "<git stderr>"}` |

There is no `401`, `403`, `404`, `409` or `422` produced by these handlers.

## What the Vibe Source Control dialog calls

`botui/ui/suite/vibe/dialog-git/04_data.js`:

| Dialog action | Call | Reads |
|---|---|---|
| load status | `GET /api/git/status?repo=<validated current project>` | `data.files`, `data.branch`; `data.error` is shown as unavailable rather than clean |
| load branches | `GET /api/git/branches?repo=` | `data.branches[].name` |
| switch branch | `POST /api/git/branch/<name>?repo=` | `data.status === "failure"` |
| load log | `GET /api/git/log?repo=` | `data.log || data.commits` (only `commits` exists) |
| pull / push | `POST /api/git/pull|push?repo=` | `data.status === "failure"` |
| commit | `POST /api/git/commit` with `{message, repo, files}` | `data.success === true \|\| data.status === "success"` |

Two other callers exist: `botui/ui/suite/js/git.js` (the older editor panel,
same routes without `repo`) and the Vibe toolbar, which no longer uses this
family for its branch combo — it reads
`/api/vibe/projects/:project_id/branches`
(`botui/ui/suite/vibe/vibe-shell/toolbar/03_controls.js:248-268`), because these
routes only resolve checkouts under the workspace root.

## Not present

| Capability | Status |
|---|---|
| Diff between two commits (`from`/`to`), staged-only diff | Not implemented. |
| Amend, sign-off, author override | Not implemented. |
| Merge, rebase, cherry-pick, stash, reset, tag | No route. |
| Remote management, fetch, non-fast-forward pull | No route; pull is `--ff-only origin`. |
| Force push | No route and no parameter. |
| Ahead/behind counts, upstream tracking | Not returned. |
| Pagination or filters on status, tree, branches, log | None; log is fixed at 20 commits. |
| Per-bot or per-tenant authorization | None beyond the workspace-root containment check. |
| Default checkout fallback | Removed (#4506); unavailable repositories are explicit errors instead of `/tmp/git-repo`. |

## See also

- [Vibe API](./generated/api-vibe.md) — the per-project endpoints the Vibe shell uses
- [Editor API](./editor-api.md) — edit files before committing
- [Terminal API](./terminal-api.md) — run a command in the same workspace
- [Network Contract](../02-architecture-packages/network-contract.md) — base URL and ports
