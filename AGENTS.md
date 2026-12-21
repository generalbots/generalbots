GOAL: Process all github issues off-line first codeing, let github ci do the work and download release here to test and fix code, loop, until no more issues openened. And parallel off-line code, do not depend on response to continue coding. Commenting issues and webtesting before clsogin issues, respect those rules of agents.md here. Letting botbook updated if changed.

**Operating model:** run the [Parallel Issue Loop](#-parallel-issue-loop--mandatory-operating-model) below — never idle while compiling, fan out up to 8 agents (one issue each), close an issue only with browser/test evidence, and loop until zero open issues.

## Start Here — Contributor Navigation

- **Environment setup (rootless web dev or system-wide):** [Contributor Setup & Repository Map](#contributor-setup--repository-map) · [Runtime-only prerequisite check](#runtime-only-checks)
- **UI, design system and product surfaces:** [Workspace Structure](#workspace-structure) · [BotUI Development Mode](#botui-development-mode) · [DESIGN-SYSTEM.md](DESIGN-SYSTEM.md)
- **Feature selection and targeted tests:** [Task-to-file map](#task-to-file-map) · [workspace-test-matrix.toml](workspace-test-matrix.toml) · [Local UAT stack](#local-uat-stack-required-before-closing-issues) · [Mandatory Browser Testing](#mandatory-browser-testing)
- **Security and secrets:** [Security Directives](#security-directives---mandatory) · [Secrets & IPs](#secrets--ips) · [SECURITY.md](SECURITY.md)
<p align="center"><img src="logo.svg" alt="General Bots" width="200"></p>

## Non-Negotiable Rules

| Rule | Directive |
|------|-----------|
| **Language** | 🌐 ALWAYS respond in English regardless of the user's language — answer directly and concisely |
| **Design System** | 🎨 `DESIGN-SYSTEM.md` at the repo root is the **mandatory standard for every UI in General Bots** (suite, cloud, login, assistant, splash, desktop). Use the `--id-*` identity tokens, local fonts and the accent-only theming contract. The default theme equals the design system exactly; other themes may vary **only the accent color**. Never introduce ad-hoc colors, fonts, radii or shadows. |
| **Temp files** | Stop saving `.png`/files on repo root — use `~/.cache/vibe/tmp/` (or `~/.cache/vibe/opencode/` for logs/screenshots; create dirs if missing). NEVER create new files on root — **exception:** `DESIGN-SYSTEM.md`, the mandatory UI standard, is committed at the root by explicit decision |
| **Backups** | NEVER create `.bak`/`.old`/backup dirs in the repo — use `~/.cache/vibe/tmp/` only; never commit them |
| **Boteval cost** | ✅ Boteval runs on **CI only** (`ci.yml` → `evaluate` / `boteval-run`). ❌ NEVER run `boteval` / `boteval-run` locally or in dev — every task spends paid model calls. Results live in the CI run report only — do not re-run locally for verification, and do not store e2e run history in the repo. |
| **Secrets** | ❌ NEVER include sensitive data (IPs, tokens, passwords, keys) in AGENTS.md or any documentation. Never hardcode credentials in source — use `generate_random_string()` or env vars. Secret files go in `~/.cache/vibe/tmp/` only |
| **Bot restarts** | ❌ NEVER restart botserver for `config.csv` changes — DriveMonitor auto-reloads on ETag change (~10s) |
| **Branching** | ❌ NEVER change git branches without explicit user approval |
| **Todos** | 📋 Update the todo list REGULARLY — after every completed step, when starting a new phase, and whenever priorities change. Long stretches without todo updates are forbidden |
| **CDP control** | 🖥️ Browser automation MUST be fragmented: one short script = ONE action, print state, STOP. NEVER generate long all-in-one CDP scripts that batch many steps silently |
| **Browser driver** | 🌐 **Chrome or Firefox**, driven by **Python over the CDP/DevTools endpoint** (9222). ❌ **Playwright, Puppeteer and Selenium are FORBIDDEN** — no dependency, no import, no script, no CI install. Keep at most **4 tabs** open at once (one per active issue); recycle a finished issue's tab immediately. Never close the browser itself |
| **Containers** | 🧱 Everything runs on **Incus** (`incus` CLI, `images:ubuntu/24.04`). ❌ NEVER document or script `lxc`/`lxd` as the container layer — LXC is not a supported runtime for us (`raw.lxc` in an `incus config set` is an Incus config key and stays). |
| **License** | The project is **MIT** and the copyright holder is **General Bots**. ❌ NEVER describe our own code as AGPL/GPL. ✅ Third-party AGPL notices (Stalwart, Forgejo, Garage, Skytable) are correct and MUST stay |
| **Diesel schema** | 🗄️ `table!`/`joinable!` live ONLY in the `botschema` crate (#1497). NEVER copy a table into a feature crate — re-export `pub use botschema::<table>;`. Change schema via a migration → `diesel migration run` → `diesel print-schema` → update `botschema` → commit. There is no guard script for this today: the rule is enforced in review. |
| **Plans** | 🗂️ Plans, roadmaps, task lists and status tables are stored as **GitHub issues** — an epic (`type:epic`) with one child issue per phase or workstream, progress tracked in their checklists and comments. ❌ NEVER write a plan as documentation: not in `botbook/`, not in a new `.md` file, not in a README. Documentation describes what the product does today; what we intend to do lives in issues. |
| **i18n** | 🌍 NEVER hardcode a user-facing string in suite HTML/JS (no Portuguese, no English literals added by hand). HTML uses `data-i18n` (plus `data-i18n-placeholder`, `data-i18n-title`, `data-i18n-aria-label`) with a catalog key; JS uses `gbT("key", "English fallback")`. Every new or changed key MUST be added to **all** locale catalogs (`botlib/locales/{en,it,ru,pt-BR,es,fr,de,ja,ko,zh-CN}/*.ftl`, one `.ftl` per feature). ❌ NEVER invent `auto-*` keys (machine-generated, no catalog entry — see #2542) and never reuse a key whose meaning does not match. Writes to a status region also need `role="status" aria-live="polite"`. |

### Ports (quick reference)
8080 = botserver API · 3000 = suite · 4000 = cloud · 5000 = login
- Test suite: http://localhost:3000 | cloud: http://localhost:4000 | login: http://localhost:5000
- Test login here: http://localhost:5000/login
- **Login/Signup exclusivity:** `login.generalbots.org` (port 5000) is the **only** domain serving login/signup. Port 4000 (cloud) does NOT serve them — `/login` or `/signup` on 4000 redirects to 5000.

### Local UAT stack (required before closing issues)

Use the provisioned local stack environment; do not launch `target/debug/botserver`
directly, because without `BOTSERVER_STACK_PATH` it falls back to an empty/default
directory configuration and login/signup will fail with invalid directory credentials.

```bash
source /workspace/work/local-auth/webenv
bash /workspace/work/local-auth/boot
```

The helper uses `~/.cache/vibe/gb-uat-local/web-stack`, Zitadel on `8300`, and the suite/login
hosts on `3000`/`5000`. If Zitadel was restarted independently, resume it first with
`bash /workspace/work/local-auth/resume-directory`, then restart botserver from the
same sourced environment. Check that only one process owns the API port before
starting another instance.

For authenticated local browser UAT, create the two disposable test accounts with
`/workspace/work/local-auth/accounts.py rodriguez create` and
`accounts.py eric create`, then run each command with `check`. Generated passwords
are stored only under `~/.cache/vibe/gb-uat-local/*.local`; never copy them to the repository
or an issue. If the helper reports `AUTH-7fs1e`, the local Zitadel bootstrap PAT is
stale and the directory stack must be resumed or reprovisioned before testing.

### Fresh-stack recovery (required when provisioning is retried)

Use the local-auth helper above as the single supported startup path. Do not
launch `botserver --noconsole` directly and do not create `.provisioned` by
hand: that bypasses component provisioning and can leave Vault, PostgreSQL or
the directory service in a misleading half-ready state.

When a rootless stack is intentionally provisioned in a non-default prefix,
the installer cache must be the cache directory inside that same stack. Before
retrying, copy only verified artifacts into
`<prefix>/web-stack/botserver-installers` and export `BOTSERVER_INSTALLERS_PATH`
to that directory. Never put installer artifacts, credentials or generated
backups in the repository.

If a retry has already created a partial local database, stop PostgreSQL
through the helper, move its data directory to `~/.cache/vibe/tmp/` with a timestamp (do not
delete it), initialize a fresh database through the helper, and rerun
provisioning. Confirm Vault with its bundled CLI (`status -format=json`) and
require both `initialized: true` and `sealed: false` before UAT.

The PostgreSQL cluster must be initialized with `gbuser` as the bootstrap
role (the bundled installer uses `initdb -U gbuser`). Do not initialize a
fallback cluster as an unrelated OS user: botserver must be able to create the
per-bot databases, and a wrong owner produces `permission denied to create
database` during startup.

Migration failures must be fixed in migration SQL and recompiled before another
startup attempt. Migrations extending tables created by consolidated migrations
must use idempotent `ADD COLUMN IF NOT EXISTS` and explicit PostgreSQL casts for
catalog `name[]` comparisons. Do not mark a stack provisioned or close an issue
while migrations are failing.

### Mandatory Browser Testing
- 🚨 **ALL bot tests MUST be done via Chrome or Firefox, driven by Python over the CDP/DevTools port.** ❌ **Playwright/Puppeteer/Selenium FORBIDDEN** (no dependency, import, script or CI install). ❌ FORBIDDEN to use direct WebSocket scripts — only the browser reflects the real state of chat, suggestions, buttons, network errors.
- 🚨 EVERY web-facing task (login, dashboard, settings, etc.) MUST be browser-tested before marking complete. **At most 4 tabs open at once (4–6 windows max), one per active issue; recycle a finished issue's tab immediately; NEVER close the browser itself.**
- 🔧 No browser on PATH? Use the provisioned Chrome for Testing headless shell: `~/.cache/vibe/chrome/chrome-headless-shell-linux64/chrome-headless-shell --no-sandbox --remote-debugging-port=9222 --user-data-dir=~/.cache/vibe/tmp/<name>-profile about:blank`. Probe with `http://127.0.0.1:9222/json/version`, drive with a raw WebSocket (Python stdlib or `websocket-client`); see `~/.cache/vibe/tmp/cdp_raw_test.py` for a working 100-line client.
- Tool trouble? Go to the official website for proper install/instructions.

### Secrets & IPs
- ❌ NEVER create files with secrets in the repository root. Secret files go in `~/.cache/vibe/tmp/` only (persists across reboot, not git-tracked, prevents accidental commits):
  - ✅ `~/.cache/vibe/tmp/vault-token-gb` — Vault root token
  - ✅ `~/.cache/vibe/tmp/vault-unseal-key-gb` — Vault unseal key
  - ❌ `vault-unseal-keys` — FORBIDDEN (tracked by git)
  - ❌ `start-and-unseal.sh` — FORBIDDEN (contains secrets)
- ❌ NEVER write internal IPs to logs or output. Mask IPs when debugging (e.g. "10.x.x.x" not "10.0.0.1"). Use hostnames instead of IPs in configs and documentation.

### Bot Source Rules
- ✅ `.bas` tool scripts ARE committed in git for git-owned bots (reform #1501/#1505) — the bot's ALM repository is the source of truth, not Drive; `.ast` caches and `work/` copies are build artifacts, never sources
- ✅ `bottemplates/` ships source templates in the monorepo (reference material, not a bot's runtime source)
- ✅ **Git-owned bots (reform #1501/#1505): the ALM repository is the source of truth** — `.gbdialog/` (tools) and `.gbot/` (channel prompts) live in the bot's repo, pulled every 15 s by `git_bot_monitor` and materialized into `work/{branch}.gborg/{branch}.gbai/{bot}.gbdialog|{bot}.gbot/`. Drive copies of those two prefixes are archived to `{bucket}/archive/{bot}-{stamp}/`, never read. `.gbkb`/`.gbdrive` stay in Drive.
- 🚨 **A bot without `PROMPT-{CHANNEL}.md` in its work-dir `.gbot/` silently answers with the generic fallback prompt** (`load_system_prompt_for_channel` in `botserver/src/core/bot/ws/message.rs:16`) — no error is logged, tools simply stop being called (e.g. `classify_media` never fires). Shipped templates must therefore commit their `.gbot` prompts with the tool (`templates.rs` → `config_files`, `persist_config_to_git`, `bot_config::write_config_files`); `git_config` recovers orphaned Drive/archived `.gbot` on boot, and the archive pass refuses to delete a Drive `.gbot` that is not in the repo yet.
- The **runtime** materializes and loads bots through Drive (OtterIO `.gbai` buckets) — see `botserver/src/main_module/drive_monitors/`. For git-owned bots that Drive tree is a materialized copy of the bot's ALM repo (`git_bot_monitor`, every 15 s); a change made straight in Drive is out-of-band and gets archived. Never point code at local filesystem paths.

---

## 🔁 Parallel Issue Loop — Mandatory Operating Model

**Rule:** the loop never stops because something is compiling, and never closes an issue without evidence. One session drives; agents execute; the driver verifies.

### The loop

```
1. Pick the next OPEN issue(s)                          → gh issue list --state open
2. Start the ten-binary runtime build in the background (never block) → nohup cargo build -p botgateway -p botrealtime-role -p botoffice -p botagents -p botinference -p botvibe-control -p botvibe-host -p botmail -p botscheduler -p botintegrationworker -p botui > ~/.cache/vibe/opencode/build.log 2>&1 &
3. Fan out up to 8 agents, ONE ISSUE EACH                → subagent(background=true)
4. While they run: continue with non-overlapping work    → never poll, never sleep
5. Agent result arrives → driver checks the evidence
6. Evidence good → gh issue close --reason completed
   Evidence bad  → comment the FAIL table, leave OPEN
7. Restart the gateway/realtime pair with the new binaries, re-run the UAT that the fix targets
8. Repeat from 1 until `gh issue list --state open` is empty
```

### Fan-out contract

| Item | Rule |
|------|------|
| **Issue scope** | Work the next open issue in this repository. **Another colleague works in this same worktree** — never edit or commit files they own; stage explicit paths only |
| **Agents per batch** | Up to **60** in parallel on offline office issues (no UAT while the user tests later); one issue per agent, never two agents on the same issue. `vibe3` is an active parallel bucket; lanes may take issues from either label |
| **Offline batch workflow** | Work the open `vibe2` office issues one by one, 50-60 per batch across `vibe2` and `vibe3`: each lane edits code and its offline regression only — no server, no browser, no cargo; the driver commits the batch with explicit paths, pushes to `dev2` per CI, and applies the `committed` label. The user runs the live tests afterwards |
| **Lane I/O** | Lanes read files with the file tools/API (read/grep), not with heavy shell/pty sessions, so fifty parallel lanes do not overload the machine |
| **UAT browser slots** | Every UAT lane keeps **one tab**, and at most **6 Chrome/Firefox windows** may run on this host at once. A lane that cannot get a window waits and retries; it never opens a second tab or kills another lane's browser |
| **When a code lane finishes** | The driver commits the paths, pushes per CI, and applies the `committed` label to the issue with the commit sha in the closing comment |
| **Closure gate** | Close an issue only with (a) a passing regression run quoted in the comment and (b) a real-browser UAT verdict for every visual/interaction criterion, or an explicitly recorded gap the driver accepts. An offline-only run is not UAT; say so in the comment instead of implying it |
| **Overlap** | Agents must own **disjoint files**. Two agents may never edit the same crate/UI app |
| **Code agents** | Read the issue + comments, fix in the working tree, **no commit / no push** — the driver commits |
| **UAT agents** | Browser-only: run the dialog, screenshot, comment PASS/FAIL; no code changes |
| **Compilation** | ❌ NEVER run `cargo` while another build is running — check `ps aux \| grep -E "[c]argo\|[r]ustc"` first. The driver builds the ten-binary runtime set (gateway, realtime, office, agents, inference, Vibe control/host, mail, scheduler and integrations) plus `botui` in one shared Cargo graph; the repo job cap protects memory while independent link steps overlap |
| **Server** | ❌ Agents never restart, rebuild or kill gateway/realtime services — only the driver does, after a build completes |
| **Browser** | Chrome or Firefox driven by Python over CDP. At most **4 tabs** open at once (4–6 windows max), one per active issue; recycle a finished issue's tab immediately. ❌ No Playwright/Puppeteer/Selenium. Never navigate or close a tab another **active** agent owns; close the browser only on explicit request |
| **Shared worktree** | A colleague commits to the same `dev2` worktree. ❌ Never `git add -A` or stage a whole directory; stage **explicit file paths** from the lane report only. Check `git log -3` and `git diff --cached --name-only` before each commit, `git pull --rebase --autostash` before each push, never force-push, and never touch files outside your issue (vibe, store, notepad, monitoring, clock, recycle) |
| **Screenshots** | `~/.cache/vibe/opencode/uat<issue>_<case>.png` — never in the repo |
| **Closure** | Only the driver closes an issue, and only when the comment body shows per-criterion evidence (screenshot paths, command output, file:line) |

### UAT agent prompt template

```
Read AGENTS.md. You own issue #<N> "<title>". Run its UAT in the live app:
- Firefox CDP http://127.0.0.1:9224 (Python, no Playwright); open your OWN new tab at http://localhost:3000/default
  (authenticated). Keep at most 4 tabs; NEVER close or navigate other tabs.
- One message at a time: send, wait, read the reply, decide the next message.
- Screenshots → ~/.cache/vibe/opencode/uat<N>_case<k>.png
- Never restart/rebuild botserver, never run cargo, never commit or push.
- Finish with ONE issue comment: per-criterion table (criterion | observed | PASS/FAIL),
  screenshot paths, broken behaviour. Close ONLY if every criterion passes with evidence.
```

### Code agent prompt template

```
Read AGENTS.md. You own issue #<N> "<title>". Root-cause it offline and fix it.
- Only touch files in <owned area>; another agent owns the rest.
- Do NOT commit or push; leave the changes in the working tree.
- Do NOT run cargo while a build is running (check `ps aux | grep -E "[c]argo|[r]ustc"`).
  Validate with `rustfmt --emit stdout <file> >/dev/null` and `node --check <file>`.
- No unwrap/expect/panic, no #[allow], no new files at the repo root, no CDN links, files < 450 lines.
- Report: root cause (file:line), changed paths with a short diff, what still needs a running server, validation output.
```

### Driver checklist after every batch

- [ ] Every returned agent result has evidence attached (screenshots, test output, file:line)
- [ ] Issues with evidence closed; issues with gaps commented and still open
- [ ] Build finished → restart `botserver` → re-run the targeted UAT → update the comment
- [ ] `cargo test -p <touched crate>` green before commit
- [ ] Commit split by area (sheet, docs, chat, …), then `git push alm main` and `git push origin main`
- [ ] `botbook/` updated when user-facing behaviour changed
- [ ] `gh issue list --state open` re-read and the next batch started

---

## Workspace Structure

### Contributor Setup & Repository Map

Start from the repository root (the directory that contains `DEV-DEPENDENCIES.sh`, `Cargo.toml` and `AGENTS.md`). Do not copy secrets, real endpoints or machine-specific paths into this guide.

#### Setup and lifecycle scripts

| Entry point | Working directory & prerequisites | Side effects | Next verification |
|---|---|---|---|
| `./DEV-DEPENDENCIES.sh --user` | Repository root; non-root Linux web setup; needs a host C compiler (`cc`/`gcc`) and `curl`/`sha256sum`; optional `--desktop-check` is Debian 13 only | Rootless, web-only build: creates `${GB_LOCAL_PREFIX:-.local}` with `cargo`, `rustup`, `bin`, verified runtime package cache, `libpq` links and `web-stack`; writes `.cargo/config.toml` project defaults and the local Cargo config with `gcc` + `mold`; does not install GTK/WebKitGTK unless `--desktop-check`; no root writes | `./restart.sh --user` |
| `sudo ./DEV-DEPENDENCIES.sh` | Repository root; root on supported Linux family | System-wide developer setup: installs runtime packages via `DEPENDENCIES.sh`, compilers/linkers (`clang`, `lld`, `mold`), `-dev` headers, protobuf, Rust and cargo audit tools; creates `.cargo/config.toml` when absent; starts background `cargo install` for audit tools | `cargo build -p botserver --bin botserver` (or `./restart.sh`) |
| `./PROD-DEPENDENCIES.sh --check` | Repository root; non-root Linux/macOS; runtime-only published binaries | Read-only prerequisite report; no installs or writes. Linux delegates to `DEPENDENCIES.sh --check`; macOS reports packaged desktop limits; Windows uses `PROD-DEPENDENCIES.ps1 -Check` | Exit status and printed missing-item list |
| `./DEPENDENCIES.sh --check` / `sudo ./DEPENDENCIES.sh --install` | Repository root; Linux package matrix; `--install` requires root | Direct runtime implementation used by the entry points: `--check` is read-only; `--install` installs runtime packages and configures the `incus-admin` service group (`GB_SERVICE_USER`, default `$SUDO_USER`) | Re-run `--check`, then `./PROD-DEPENDENCIES.sh --check` |
| `./restart.sh --user` | Repository root; after `DEV-DEPENDENCIES.sh --user`; non-root | Builds the role binaries (or `botserver` + `botui` when `GB_SERVER_ROLE=all`) into the local prefix, provisions `${BOTSERVER_STACK_PATH:-.local/web-stack}` only when `.provisioned` is absent, starts botserver/botui and writes logs under the prefix; does not erase data. Optional `--uat` runs the directory-login verification | Check the prefixed `botserver.log`/`botui.log` and the health endpoint printed by the start path (`PORT` defaults to `3080` in user mode) |
| `./restart.sh` | Repository root; system-wide dev stack with `.env`, Vault, PostgreSQL and BotModels dependencies | Kills running `botserver`, `botui`, role binaries, `botmodels`/uvicorn and their child processes, rebuilds, sources `.env`, starts BotModels and the API/UI; no data reset | `curl http://localhost:8080/health`, `tail -f botserver.log botui.log` |
| `./reset.sh` | Repository root; interactive destructive developer reset — **do not use for the rootless stack** | **Destructive:** deletes `botserver-stack/`, `botserver/botserver-stack/`, `work/`, `.env`, logs and `botserver`/`botui`/`botmodels` state; kills processes and ports 8080/3000; requires typing `PRUNE`; then rebuilds via `./restart.sh` | Post-reset health output; for rootless work prefer removing only the documented `~/.cache/vibe/gb-uat-local/web-stack` path with the helper |

Windows entry points have a Windows host scope: `DEV-DEPENDENCIES.cmd` checks Git/Cargo/Rust and adds the `x86_64-pc-windows-gnu` target, MinGW and PostgreSQL `libpq` under `C:\pgsql\pgsql` (sets `PQ_LIB_DIR` and edits `.cargo\config.toml`); `DEPENDENCIES.ps1` installs/verifies Windows build prerequisites; `PROD-DEPENDENCIES.ps1 -Check` is the read-only runtime prerequisite report and `PROD-DEPENDENCIES.ps1 -Install` prints remediation without downloading or installing; `restart.ps1` is the Windows restart entry point (`GB_SERVER_ROLE=all` selects `botserver` + `botui`). The Linux service stack, Incus agent and rootless `DEV-DEPENDENCIES.sh --user` path are Linux-only.

Cargo configuration note: `.cargo/config.toml` is checked in with shared defaults (parallel jobs, line-level debug info, 256 codegen units). `DEV-DEPENDENCIES.sh` may rewrite it; in `--user` mode the machine-local linker/`PKG_CONFIG_PATH` settings live in `$CARGO_HOME/config.toml`, so keep personal linker paths out of the checked-in file.

#### Runtime-only checks

Run `./PROD-DEPENDENCIES.sh --check` when you only need to run published binaries; it never installs anything. On Linux it calls `DEPENDENCIES.sh --check`; on macOS it reports the unsigned desktop-bundle limitations; on Windows use `PROD-DEPENDENCIES.ps1 -Check`. Use `DEV-DEPENDENCIES.sh --user` only when you need to compile the rootless web stack.

#### Task-to-file map

| File or directory | Open it when you need… |
|---|---|
| `README.md` | Product overview, component dependency graph, module responsibility matrix and data-flow patterns |
| `AGENTS.md` | Mandatory working rules, offline/parallel issue loop, setup, UAT and security directives (this guide) |
| `DESIGN-SYSTEM.md` | Mandatory UI standard: `--id-*` tokens, local fonts and accent-only theming for every UI surface |
| `Cargo.toml` | Workspace members, default build members, shared profiles and exclusions (for example vendored office crates and `botdevice`) |
| `Cargo.lock` | Generated by Cargo; reproducible locked dependency versions for all workspace builds |
| `.cargo/config.toml` | Checked-in Cargo build/linker defaults; regenerated or extended by `DEV-DEPENDENCIES.sh` |
| `botserver/Cargo.toml` | BotServer package features (for example `all-apps`, agent/VM/channel features) and binaries such as `botserver-tools` |
| `.env.example` | Template for local `.env` variable names; copy it to a git-ignored `.env` and fill real secrets only locally or in Vault |
| `INFRA.md` | Incus/container infrastructure, deployment topology and operations context |
| `NETWORK.md` | Network contracts, hostnames, ports, proxies and service connectivity |
| `SECURITY.md` | Security policy, reporting and deployment hardening guidance |
| `UAT.md` | User-acceptance test procedures and evidence expectations; pair with the Local UAT stack and browser-testing sections above |
| `workspace-test-matrix.toml` | Crate/package test matrix for targeted `cargo test` runs and CI parity; selects which packages a change must test |
| `.github/workflows/` | GitHub Actions CI, deploy, release, security and BotBook publishing definitions that run the gates after pushing `dev2`/`main` |
| `.forgejo/workflows/` | Forgejo/ALM mirror workflows (ALM remote checks and sync); not a substitute for GitHub CI gates |


### Ports & Services

| Port | Service | Domain | Content | Auth | Routing |
|------|---------|--------|---------|------|---------|
| **3000** | Suite (botui) | `localhost:3000` | `botui/ui/suite/*.html` — HTMX apps, chat, desktop | ✅ GB_LOGIN_URL injected | Reverse proxy → botserver `/api/*`, `/ws` |
| **4000** | Cloud (botui) | `localhost:4000` | `botui/ui/cloud/*.html` — store, dashboard, plans, offers | ❌ No login/signup — redirects → 5000 | URL rewriting (`/store` → `store.html`), GB_LOGIN_URL injected |
| **5000** | Login (botui) | `login.generalbots.org` | `botui/ui/login/*.html` — login, signup | ✅ Only domain with auth | Serves CSS/JS/images from cloud via proxy |
| **8080** | API (botserver) | `localhost:8080` | API endpoints + fragments | ✅ Bearer token | `/api/*`, `/cloud/partials/*`, `/ws` |
| **—** | Desktop (botapp) | Tauri 2 | Shell wrapper | N/A | N/A |

### Cloud UI — Who Serves What

| Port | Serves | Does Not Serve |
|------|--------|----------------|
| **3000** (suite) | `botui/ui/suite/*` — chat, apps, desktop | ❌ `/cloud/*` (explicit 404) |
| **4000** (cloud) | `botui/ui/cloud/*.html` — store, dashboard, plans, offers | ❌ `/login`, `/signup` (redirects 307 → 5000) |
| **5000** (login) | `botui/ui/login/*.html` — login, signup | Auth only |
| **8080** (botserver) | API (`/api/cloud/*`), fragments (`/cloud/partials/*`), WebSocket | ❌ Complete HTML pages |

**Rule:** botserver NEVER serves complete HTMX pages — only API endpoints and HTML fragments. Complete cloud pages are statically served by botui from `botui/ui/cloud/`.

**`GB_LOGIN_URL` Injection:** Both 3000 and 4000 inject `<script>window.GB_LOGIN_URL = "http://localhost:5000";</script>` into `<head>`, letting the frontend redirect to port 5000 without hardcoding. Controlled by `LOGIN_URL` env var (default `http://localhost:5000`).

### Key Paths
- **Binary:** `target/debug/botserver` (run from `botserver/` directory)
- **Env file:** `.env` at the repository root (git-ignored)
- **Suite UI:** `botui/ui/suite/` · **Cloud UI:** `botui/ui/cloud/` · **Login UI:** `botui/ui/login/`
- **Cloud API:** botserver `/api/cloud/*` · **Cloud fragment:** botserver `/cloud/partials/sidebar.html`

### BotUI Development Mode
- BotUI serves static HTML/JS/CSS directly from `botui/ui/` — **NO recompilation needed** for frontend changes; refresh the page.
- Only Rust changes in `botui/src/` require rebuild (`cargo build -p botui`).

### Android preparation and mobile browser checks

Run these commands from the repository root on Linux x86_64. Use Java 17 or newer, curl, unzip and sha256sum. Rust builds also need rustup and Cargo. The helper detects the local Rust installation from `./DEV-DEPENDENCIES.sh --user`.

| Command | What it verifies or prepares |
|---|---|
| `./scripts/dev-mobile-.sh --doctor --check --emulator` | Read-only check of tools, missing packages, estimated disk space per filesystem and KVM access for the full workflow. Omit either workload flag for a smaller estimate. |
| `./scripts/dev-mobile-.sh` | Prepare the SDK, Gradle's compile SDK and build tools, NDK and both Android Rust targets. Review the SDK license prompts interactively. |
| `./scripts/dev-mobile-.sh --check` | Run the BotApp mobile checks for `aarch64-linux-android` and `x86_64-linux-android` sequentially, using the NDK toolchain and the mobile CI feature set. |
| `./scripts/dev-mobile-.sh --emulator` | Prepare and start the isolated headless API 35 x86_64 AVD. This skips the compiler setup unless combined with `--check`. |

The helper reuses `ANDROID_HOME`, `ANDROID_SDK_ROOT` or an existing `~/Android/Sdk`, in that order. Otherwise it uses `.local/android/sdk`. Set `GB_LOCAL_PREFIX` to move the local tools and AVD to a larger volume. Set `CARGO_TARGET_DIR` separately to move Rust output.

Prefer a host with accessible KVM. Software emulation can time out. The helper checks `sys.boot_completed` on the selected device, prints the log path and stops its own emulator on failure. Set `GB_ANDROID_PORT` (default 5554) and `GB_ANDROID_BOOT_TIMEOUT` (default 600 seconds) as needed. Use the printed ADB command to stop a successful run.

Record the Rust checks, emulator boot and app launch separately. The helper does not install an APK. For an APK, follow `.github/workflows/mobile-artifacts.yml` with a reachable HTTPS `GB_MOBILE_SERVER_URL` serving both `/suite/desktop.html` and the API. Keep credentials out of build inputs.

For a quick layout check, open BotUI's `/mail`, `/calendar` and `/chat` in Chrome at 390 × 844 and desktop width. Check that the drawer leaves titles readable, the inbox finishes loading or explains why it cannot, the calendar changes weeks, and typing and Send fit in the viewport. Report signed-out or unavailable services separately from layout results. A browser viewport check does not verify the Android WebView.

### Absolute Paths for HTMX Apps
Subdirectory apps (e.g. `/suite/social/social.html`) injected into `/suite/desktop.html` via HTMX: relative paths resolve against `/suite/desktop.html`, NOT the app's directory → 404s (`/suite/social.css`).

**Fix:** ALL resource references in subdirectory app HTMLs MUST use absolute paths starting with `/suite/`:
```html
<!-- ✅ CORRECT — works in both direct nav and HTMX injection -->
<link rel="stylesheet" href="/suite/social/social.css" />
<script src="/suite/social/social.js"></script>

<!-- ❌ WRONG — 404 when injected via desktop launcher -->
<link rel="stylesheet" href="social.css" />
<script src="social.js"></script>
```

---

## Architecture Overview

### Chat Flow

```
User Message (WebSocket) → botserver/src/main_module/ws/handler.rs
  1. WS Connection        → UserSession created, session_id generated, Redis connected
  2. start.bas            → runs ONCE per session (OtterIO {bot}.gbai/{bot}.gbdialog/start.bas)
                           ADD_SUGGESTION calls; Redis flag session:{id}:initialized prevents re-run
  3. Message Processing   → stream_response(): IF message_type == 6 → TOOL_EXEC (bypass LLM)
                           ELSE → KB injection (USE_KB) → LLM generate_response()
  4. Tool Execution       → TOOL_EXEC (type 6): direct .ast run via Rhai ScriptService::run()
                           No LLM, no KB — immediate response in chat
  5. LLM Response         → Groq/OpenAI/etc: System + KB + History prompt, streaming via WS chunks
  6. Frontend Display     → botui HTMX/WS: append to #chat-messages, suggestion buttons from
                           Redis suggestions:{bot}:{session}, tool buttons (MessageType 6)
```

### Message Types

| ID | Name | Purpose | LLM Used? |
|----|------|---------|-----------|
| 0 | EXTERNAL | External message | No |
| 1 | USER | User message | Yes |
| 2 | BOT_RESPONSE | Bot response | No |
| 3 | CONTINUE | Continue processing | No |
| 4 | SUGGESTION | Suggestion button | Yes |
| 5 | CONTEXT_CHANGE | Context change | No |
| 6 | **TOOL_EXEC** | **Direct tool execution** | **No — bypasses LLM** |

**TOOL_EXEC (Type 6):** frontend sends `message_type: 6` → backend executes the tool `.ast` directly via Rhai. NO KB injection, NO LLM call. Result appears immediately in chat.

---

## Bot Scripts Architecture

### start.bas — Session Entry Point
- Runs on WebSocket connect; runs again on first user message (blocking, once per session)
- Sets Redis key `session:{session_id}:initialized`; subsequent messages skip it
- Purpose: load suggestions via `ADD_SUGGESTION`, init bot memory, set context

```basic
' start.bas
ADD_SUGGESTION "Check inventory"
ADD_SUGGESTION "Create report"
ADD_SUGGESTION "Send email"
TALK "Hello! I'm your assistant. How can I help?"
```

### tables.bas — Database Schema
**SPECIAL FILE — DO NOT CALL WITH CALL.** Parsed automatically at compile time; defines tables for `sync_bot_tables()`; creates/updates DB schema.

```basic
' tables.bas
BEGIN TABLE customers
    id UUID PRIMARY KEY
    name VARCHAR(255)
    email VARCHAR(255)
    created_at TIMESTAMP
END TABLE

BEGIN TABLE orders
    id UUID PRIMARY KEY
    customer_id UUID REFERENCES customers
    total DECIMAL(10,2)
    status VARCHAR(50)
END TABLE
```

### {tool}.bas — Tool Scripts
- **Source:** the bot's repo `.gbdialog/{tool}.bas` (git-owned bots — ALM repo) → materialized into the work dir `{bot}.gbai/{bot}.gbdialog/` → compiled to `{tool}.ast`. Legacy/local-dev bots keep the same work-dir layout without a repo behind it.
- **Execution:** via `CALL "tool"` or TOOL_EXEC (type 6)

```basic
' detecta.bas - Inventory checker
items = GET FROM inventory WHERE quantity < 10
IF COUNT(items) = 0 THEN
    TALK "All items well stocked!"
ELSE
    response = "Low stock items:\n"
    FOR EACH item IN items
        response = response + "- " + item.name + ": " + item.quantity + "\n"
    NEXT
    TALK response
END IF
```

### CALL Keyword
```basic
CALL "script_name"      ' In-memory procedure or .bas script
CALL "procedure_name"   ' If not in memory, looks for {name}.bas in bot's gbdialog folder
```

### DETECT Keyword
```basic
result = DETECT "folha_salarios"   ' Analyze table for anomalies (requires tables.bas)
                                   ' Calls BotModels API at /api/anomaly/detect
```

---

## Drive & Vault Operations — MANDATORY

**Sources of truth:** for git-owned bots (reform #1501/#1505) `.gbdialog/` scripts and `.gbot/` prompts live in the **bot's ALM repository** — edit them there, commit, push; `git_bot_monitor` materializes the repo into Drive within 15 s. Never "fix" those files by writing straight into Drive: the Drive copy is a materialized artifact and the next sync (or archive pass) clobbers or archives it. Drive (OtterIO `{bot}.gbai` buckets) remains the home of runtime state — `.gbkb` knowledge, `.gbdrive` user files and media — manipulated with `oc`, never by touching the local filesystem.

### Drive Bucket Hierarchy — Two Layouts

**Layout  — Org workspace (SaaS):** bucket `{org}.gborg` contains one or more workspace prefixes `{workspace}.gbai/`, each holding **several bots** — every bot is a set of sibling `{bot}.gbot`, `{bot}.gbdialog`, `{bot}.gbkb`, `{bot}.gbdrive` directories (there is NO per-bot bucket):
```
{bucket} cristo.gborg/                 # org (tenant)
└── cristo.gbai/                       # workspace = branch container
    ├── cristo.gbot/                   # bot "cristo" config
    ├── cristo.gbdialog/               # bot "cristo" scripts
    ├── otro.gbot/                     # second bot in the SAME workspace
    └── otro.gbdialog/                 # ...several .gbot inside one .gbai
```

- **Discovery:** `botserver/src/main_module/drive_monitors/` scans `.gborg` buckets → lists `.gbai/` prefixes (workspaces) → extracts bot names from object keys `{workspace}.gbai/{bot}.gbdialog/file.bas` → creates `bots` rows (one per bot).
- **Workspace ↔ Drive mismatch:** the SaaS cloud UI (`cloud_workspaces` table) is populated only by signup (`create_cloud_workspace_inner`) or the "New Workspace" API. A `.gborg` uploaded directly via `oc` gets its org + bots auto-created by drive_monitor but has **no `cloud_workspaces` row** (e.g. `salesianos.gborg` exists in Drive but salesianos does not appear in the cloud orgs page). Renaming a workspace row does NOT rename Drive bots.

### Vault credential retrieval (canonical — reuse everywhere)
```bash
source <(grep -E '^VAULT_' ${WORKSPACE}/.env)   # ONLY VAULT_* variables
export VAULT_ADDR=$VAULT_ADDR
export VAULT_CACERT=${WORKSPACE}/botserver-stack/conf/system/certificates/ca/ca.crt
export VAULT_TOKEN=$(cat ~/.cache/vibe/tmp/vault-token-gb 2>/dev/null || echo $VAULT_TOKEN)
VAULT_BIN=${WORKSPACE}/botserver-stack/bin/vault/vault
DRIVE_ACCESSKEY=$($VAULT_BIN kv get -field=accesskey secret/gbo/drive)
DRIVE_SECRET=$($VAULT_BIN kv get -field=secret secret/gbo/drive)
DRIVE_PORT=$($VAULT_BIN kv get -field=port secret/gbo/drive)
~/.cache/vibe/tmp/oc alias set local http://127.0.0.1:${DRIVE_PORT} ${DRIVE_ACCESSKEY} ${DRIVE_SECRET} --api s3v4
```

### Workflow for ANY bot file operation
1. Get credentials from Vault (above) → 2. Configure oc → 3. Pull the file to `~/.cache/vibe/tmp/` for INSPECTION.
   - `.gbkb` / `.gbdrive` content (Drive-owned): edit locally in `~/.cache/vibe/tmp/`, push back with `oc` → drive_monitor reloads.
   - `.gbdialog/` scripts and `.gbot/` prompts of a git-owned bot: make the change in the bot's ALM repo and push — NEVER write script edits back to Drive.

### Common oc operations
```bash
~/.cache/vibe/tmp/oc ls local/                                          # List all bots (each bucket = {bot}.gbai)
~/.cache/vibe/tmp/oc ls local/{bot}.gbai/{bot}.gbdialog/                # Inspect dialog files (read-only for git-owned bots)
~/.cache/vibe/tmp/oc cp local/{bot}.gbai/{bot}.gbdialog/start.bas ~/.cache/vibe/tmp/ # Read a bot's start.bas (inspection only)
~/.cache/vibe/tmp/oc ls local/{bot}.gbai/{bot}.gbkb/docs/               # List KB documents
~/.cache/vibe/tmp/oc cp ~/.cache/vibe/tmp/document.pdf local/{bot}.gbai/{bot}.gbkb/docs/        # Upload KB doc (Drive-owned content)
~/.cache/vibe/tmp/oc ls local/{bot}.gbai/{bot}.gbdrive/                 # Inspect user files/media (Drive-owned)
~/.cache/vibe/tmp/oc mb local/{bot}.gbai && ~/.cache/vibe/tmp/oc cp --recursive botserver-stack/data/system/work/{bot}.gbai/ local/{bot}.gbai/  # Upload bot
```

### LLM Configuration — Vault (single source of truth)
**Location (ALL LLM settings):** Vault per-bot path `secret/gbo/{org_id}/{branch_id}/{bot_id}`
**Global fallback:** `secret/gbo/llm` (read at boot for the base provider)

| Field | Where it lives | Description |
|-------|----------------|-------------|
| `llm-url` | **Vault** | Full URL for chat completions |
| `llm-server` | **Vault** | Base server URL |
| `llm-key` | **Vault** | API key for the LLM provider |
| `llm-model` | **Vault** | Model identifier |
| `llm-provider` | **Vault** | Provider type |
| `system-prompt` | **Vault** | Bot personality/instructions |
| `history-limit` | **Vault** | Conversation history turns |

**How it works:** 1) All LLM settings are read from Vault via `ConfigManager::get_config()` (per-bot path → nil path → global `secret/gbo/llm`). 2) Falls back to env vars `LLM_URL`/`LLM_MODEL`/`LLM_KEY` only when Vault has no value. 3) Provider auto-detected from URL pattern.

**Update LLM settings (Vault):**
```bash
export VAULT_ADDR=<vault-addr> VAULT_SKIP_VERIFY=true VAULT_TOKEN=<root-token>
# resolve org/branch from: SELECT org_id, branch_id FROM bots WHERE name = '<bot>';
vault kv put secret/gbo/<org_id>/<branch_id>/<bot_id> \
  llm-url=<chat-completions-url> llm-model=<model> llm-key=<api-key>
# Restart botserver to apply (provider is built at boot).
```

**Set global fallback (used when a bot has no per-bot entry):**
```bash
vault kv put secret/gbo/llm url=<chat-completions-url> model=<model> openai_key=<api-key>
```

---

## Chrome CDP Testing (9222)

### Start Chrome (reuse profile for persistent sessions)
```bash
# If not running:
cp -a ~/.config/google-chrome ~/.cache/vibe/tmp/chrome-persistent-profile   # preserves WhatsApp/cookies/logins
export DISPLAY=:1
google-chrome --no-sandbox --disable-gpu --remote-debugging-port=9222 \
  --remote-allow-origins=* --user-data-dir=~/.cache/vibe/tmp/chrome-persistent-profile --start-maximized &
```
Check first: `ps aux | grep "chrome.*remote-debugging-port=9222" | grep -v grep`

### Workflow
1. **One tab per active parallel issue** — keep open only as many tabs as the current batch needs (typically 3–4, one per issue being worked together). Reuse/recycle a finished issue's tab rather than stacking new ones. Open via CDP:
   `python3 -c "import requests; requests.put('http://127.0.0.1:9222/json/new?URL')"` or manually in Chrome.
2. Navigate: `http://localhost:3000/{bot}` (bot chat) or `http://localhost:4000/cloud` (SaaS cloud).
3. Interact: type messages, click suggestion buttons, execute tools.
4. 🚨 **NEVER close the browser itself** — it must stay running for the session. Individual tabs belonging to finished issues may be closed/recycled; keep the active batch's tabs as trace evidence until their issue is closed.
5. Screenshots at `~/.cache/vibe/tmp/{bot}_case{N}_{desc}.png`.

### Fragmented CDP Control (MANDATORY)
❌ NEVER generate long, all-in-one automation scripts that batch navigation + login + clicks + assertions in a single run. They hide progress, fail opaquely mid-way, and orphan state (e.g. a crashed step closed a tab and every later step died silently).

✅ **One script = ONE step.** Each step:
1. Does exactly one action (open tab, OR refresh token, OR click a button, OR read UI state, OR screenshot)
2. `print()`s what it found (URL, visible text, API status)
3. **STOPS** — results are reported before the next step is written

```python
# ❌ WRONG — 200-line script: goto → login → SSO → click folder → assert → screenshot
# ✅ RIGHT — ~/.cache/vibe/tmp/step1_open.py opens the tab and prints the landing state; DONE.
#           Then inspect output, decide next single step, write ~/.cache/vibe/tmp/step2_*.py
```

Conventions:
- Scripts live in `~/.cache/vibe/tmp/` named `{topic}_step{N}_{action}.py` (e.g. `beiner_drive_step4_sso.py`)
- Re-locate tabs/pages at the START of each script (never cache page handles across steps — a previous step may have closed or crashed the tab)
- If a step fails, diagnose from its printed state before writing the next step; never retry a batch blindly
- Between steps, keep the todo list current (see Non-Negotiable Rules → Todos)

**Hard limits (learned 2026-09-30 — long scripts froze the browser and wasted the session):**
- ❌ NEVER put a polling loop (`while`/`for` + `asyncio.sleep`) inside a script — a long script looks like a hung browser; instead read state with repeated one-shot scripts
- ❌ NEVER `asyncio.sleep()` longer than ~5 s in an action script — if the server is slow (prod `/api/files/*` calls take 16–32 s), run another small read step later
- ❌ NEVER batch two actions in one file (reload + read = two steps, two scripts)
- ✅ Keep every script under ~30 lines: locate the page by URL → one action OR one read → `print()` compact state (JSON) → exit
- ✅ Timebox the run (~60 s tool timeout); if it exceeds, kill it, split the step, keep the browser open

### Suite Apps — ALWAYS Open Inside Desktop (NEVER Direct URL)
**❌ NEVER open a suite app page directly** (`/suite/drive/drive.html`, `/suite/chat/chat.html`, etc.) — they are HTMX fragments requiring the desktop shell (`desktop.html`) to bootstrap JS modules, security context, window manager. Direct URL = broken empty shell.

**✅ Correct flow — navigate to the desktop route, never the HTML file:**
- `/drive` → desktop shell detects app "drive" → HTMX loads `/suite/drive/drive.html` into content area
- `/chat/<bot>` → desktop shell → `/suite/chat/chat.html`
- `/tasks` → `/suite/tasks/tasks.html` · `/social` → `/suite/social/social.html`

**Bot context comes from the HOST, not a query param:** test a bot on its own platform subdomain — `https://{bot}.{platform}/drive` (e.g. `https://beiner.generalbots.org/drive`). On another bot's host (`https://pragmatismo.generalbots.org/drive?bot=beiner`) the shell derives `window.__INITIAL_BOT_NAME__` from the Host header (`pragmatismo`) and the `?bot=` param is ignored — Drive then probes the wrong buckets and never renders.

**Why:** Drive app has 5 top-level tabs (Bots, My Files, Shared, Public, Root). Direct URL skips the `01_state.js` → `99_init.js` chain — no tab bar, no API calls, broken shell.

**Verification:** after login/SSO hop to `/drive`, the desktop shell must be visible (window manager, taskbar, app icons, title bar). Drive appears as a **window inside the desktop**, NOT a standalone full-page view.

**Test in Firefox:** open `http://localhost:3000/`, log in (or SSO redirect), type `/drive` in the desktop launcher; or over CDP: `http://localhost:9222/json/new?http://localhost:3000/drive` (Python only, no Playwright).

### Three Pillars of Bot Testing
- **Drive (oc)** — all bot files come from OtterIO, manipulated via `oc` with Vault credentials
- **Vault (.env)** — credentials ALWAYS from Vault; only `VAULT_*` variables may be in `.env`
- **Firefox CDP (9222)** — visual debugging ALWAYS via remote Firefox, driven by Python over the DevTools protocol (never Playwright); at most 4 tabs, one per active issue; recycle finished issues' tabs. ❌ NEVER via direct WebSocket

---

### AutoTask System
AI-driven task execution: 1) Analyze user intent ("Send email to all customers") → 2) Plan execution steps → 3) Generate BASIC scripts from available keywords → 4) Execute immediately or schedule.

**File locations:**
```
.gbdrive/
├── reports/           # Generated reports
├── documents/         # Created documents
├── exports/           # Data exports
└── apps/{appname}/    # HTMX apps (synced to SITES_ROOT)
.gbdialog/
├── schedulers/        # Scheduled jobs (cron-based)
├── tools/             # Voice/chat triggered tools
└── handlers/          # Event handlers
```

---

## LLM Navigation Guide

`/opt/gbo/data` also holds bots. **For LLMs analyzing this codebase:**
0. Bots are in drive; each bucket is a bot. Respect LOAD_ONLY.
1. Start with [Component Dependency Graph](../README.md#-component-dependency-graph) in README
2. Review [Module Responsibility Matrix](../README.md#-module-responsibility-matrix)
3. Study [Data Flow Patterns](../README.md#-data-flow-patterns)
4. Reference [Common Architectural Patterns](../README.md#-common-architectural-patterns) before changes
5. Check [Security Directives](#-security-directives---mandatory) — violations are blocking
6. Follow [Mandatory Code Patterns](#-mandatory-code-patterns) — consistency is mandatory

---

## Reset Process Notes

- **Purpose:** reset.sh cleans and restarts the dev environment; bootstrap takes 3-5 min (Vault, PostgreSQL, Valkey, OtterIO, Zitadel, LLM)
- **Timeout risk:** script can timeout on "Step 3/4: Waiting for BotServer to bootstrap"
  - Zitadel not ready within 60s → admin user creation fails; script waits indefinitely
  - **Solution:** check `botserver.log` for "Bootstrap process completed!"
- **Zitadel Not Ready:** "Bootstrap check failed" → directory service may need >60s; admin creation deferred; services still start
- **Services Exit After Start:** check logs for "dispatch failure"; check Vault cert errors: `tls: failed to verify certificate: x509`

**Manual service management:**
```bash
ps aux | grep -E "(botserver|botui)" | grep -v grep
curl http://localhost:8080/health
tail -f botserver.log botui.log
./restart.sh
```

**Reset verification:** ✅ PostgreSQL 5432 · ✅ Valkey 6379 · ✅ BotServer 8080 · ✅ BotUI 3000/4000/5000 · ✅ no errors in botserver.log

### Dev Dependencies (Hot Testing)

Use the supported entry points in [Contributor Setup & Repository Map](#contributor-setup--repository-map): `./DEV-DEPENDENCIES.sh --user` then `./restart.sh --user` for the rootless web stack, or `sudo ./DEV-DEPENDENCIES.sh` then `./restart.sh` for system-wide development. `./reset.sh` is destructive and asks for `PRUNE`; never launch `target/debug/botserver` directly or recreate `.provisioned` by hand (use the local-auth helper instead).

```bash
# start.bas must use double quotes (BASIC syntax); should show: TALK "Hello from default bot"
cat /opt/gbo/data/default.gbai/default.gbdialog/start.bas
# Verify tool registration (expected: Registered tool 'start' in database)
grep -E "Registered tool|Compiled.*start" botserver.log
```

## Security Directives — MANDATORY

### 0. Session credentials — HttpOnly cookie only (MANDATORY)

The browser session credential is the **HttpOnly `gb-access-token` cookie** on the platform
SSO domain (`Domain=.generalbots.org; Path=/; Secure; SameSite=Lax; HttpOnly`). Treat it as
the only browser token.

- ❌ **NEVER** write a JWT/session token to `localStorage`, `sessionStorage`, a URL query,
  a URL hash, an HTML page, a log line or an error message. No `gb_token`/`token` in URLs.
  The old suite-sso token-in-hash hop is a fallback **only** for hosts outside the cookie
  domain; same-domain logins must navigate clean.
- ✅ Apps authenticate by **cookie**: `fetch` with `credentials:'same-origin'`; add
  `Authorization: Bearer` only when a legitimately readable token exists (embedded/legacy
  host). Use the shared `window.GBSession` helper (`ready`, `isAuthenticated`, `token`,
  `fetch` with one `/api/auth` re-probe on 401). Never gate an app on
  `localStorage.getItem('gb-access-token')`; a cookie-only session is authenticated.
- ✅ Server extraction order is `Authorization: Bearer` → `?token=` → `gb-access-token`
  cookie. A later source is used only when the earlier one does not verify. Do not add a
  route that echoes the cookie token back to JavaScript.
- ✅ State-changing requests need CSRF: `csrf_token` cookie + `X-CSRF-Token` header plus the
  same-origin check. Logout is the only narrowly scoped credential-entry exemption.
- ✅ Logout MUST revoke the token (session cache, persisted session, JWT `jti` blacklist) and
  return `Set-Cookie` clearing `gb-access-token` for **both** the host-only and
  `Domain=.generalbots.org` scopes. Every UI logout path awaits `/api/auth/logout` before
  redirecting; `__GB_SESSION__`/`__GB_COOKIE_SESSION__` are cleared.
- ✅ Keep the cookie lifetime short (24 h max; refresh through `/api/auth`) and keep the
  `*.generalbots.org` subdomain inventory small — a compromised subdomain receives the
  cookie. Logout and token revocation must work across all hosts.
- ✅ **No anonymous workspace**: an unauthenticated browser must get the sign-in gate, never
  a desktop/Chat/Drive rendered with a guest identity. Guest chat must not expose bot Drive
  files; `/api/files/*` must stay 401 without a verified session.
- ✅ SSO UX: sign-in at `login.generalbots.org` lands directly in the caller's workspace
  (`https://{workspace}.generalbots.org`), not the cloud dashboard, and the final URL
  contains no token.

### 1. Error Handling — NO PANICS IN PRODUCTION
`botserver` serves thousands of simultaneous sessions 24/7; any `panic!` crashes the process and interrupts all users. Every error path must propagate via `Result` or be handled locally. `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!` are strictly forbidden outside tests.

```rust
// ❌ FORBIDDEN (aborts process)
let raw = std::fs::read_to_string(path).unwrap();
let cfg: Config = serde_json::from_str(&raw).expect("parse");
POOL.get().unwrap();
todo!("not implemented");

// ✅ REQUIRED (propagate via ?, or handle locally with log)
fn load_config(path: &str) -> Result<Config, ConfigError> {
    let raw = std::fs::read_to_string(path).map_err(|e| ConfigError::Io(path.into(), e))?;
    Ok(serde_json::from_str(&raw).map_err(ConfigError::Parse)?)
}
fn load_or_default(path: &str) -> Config {
    match load_config(path) {
        Ok(cfg) => cfg,
        Err(e) => { log::error!("config load failed for {path}: {e}"); Config::default() }
    }
}
```

**Quick translation table:**

| Forbidden pattern | Mandatory replacement |
|-------------------|-----------------------|
| `value.unwrap()` | `value?` (in fn returning `Result`) or `value.ok_or_else(|| Error::X)?` |
| `value.expect("msg")` | `value.context("msg")?` (anyhow) or `value.map_err(|e| Error::X(e))?` |
| `panic!("...")` | `return Err(Error::X.into());` |
| `todo!()` / `unimplemented!()` | real body, or `unimplemented!()` documented in `#[cfg(test)]`, or `return Err(Error::NotImplemented.into());` |
| `if let Some(v) = x { ... }` loose | `match x { Some(v) => ..., None => return Err(...) }` |
| `match x { Ok(v) => v, Err(_) => default }` silent | `match x { Ok(v) => v, Err(e) => { log::error!(...); default } }` |

### 2. Command Execution — USE SafeCommand
```rust
// ❌ Command::new("some_command").arg(user_input).output()
// ✅
use crate::security::command_guard::SafeCommand;
SafeCommand::new("allowed_command")?.arg("safe_arg")?.execute()
```

### 3. Error Responses — USE ErrorSanitizer
```rust
// ❌ Json(json!({ "error": e.to_string() }))
// ✅
use crate::security::error_sanitizer::log_and_sanitize;
let sanitized = log_and_sanitize(&e, "context", None);
(StatusCode::INTERNAL_SERVER_ERROR, sanitized)
```

### 4. SQL — USE sql_guard
```rust
// ❌ format!("SELECT * FROM {}", user_table)
// ✅
use crate::security::sql_guard::{sanitize_identifier, validate_table_name};
let safe_table = sanitize_identifier(&user_table);
validate_table_name(&safe_table)?;
```

### 5. Rate Limiting (IMP-07)
- Defaults: General 100 req/s (global) · Auth 10 req/s (login endpoints) · API 50 req/s (per token)
- MUST use `governor` crate; per-IP and per-User tracking; WebSocket message rate limits (e.g. 10 msgs/s)

### 6. CSRF Protection (IMP-08)
- ALL state-changing endpoints (POST, PUT, DELETE, PATCH) MUST require a CSRF token
- Use `tower_csrf` or similar; token bound to user session; Double-Submit Cookie or Header-based
- **Exemptions:** API endpoints using Bearer Token auth (stateless)

### 7. Security Headers (IMP-09) — on ALL responses
`Content-Security-Policy: default-src 'self'; script-src 'self'; object-src 'none';` · `Strict-Transport-Security: max-age=63072000; includeSubDomains; preload` · `X-Frame-Options: DENY` or `SAMEORIGIN` · `X-Content-Type-Options: nosniff` · `Referrer-Policy: strict-origin-when-cross-origin` · `Permissions-Policy: geolocation=(), microphone=(), camera=()`

### 8. Dependency Management (IMP-10)
- Application crates (`botserver`, `botui`) MUST track `Cargo.lock`; library crates (`botlib`) MUST NOT
- Critical deps (crypto, security) MUST use exact versions (e.g. `=1.0.1`); regular MAY use caret
- Run `cargo audit` weekly; update deps only via PR with testing

---

## Mandatory Code Patterns

```rust
impl MyStruct { fn new() -> Self { Self { } } }        // Self, not MyStruct
#[derive(PartialEq, Eq)]                              // Always both
struct MyStruct { }
format!("Hello {name}")                               // Inline args, not format!("{}", name)
match x { A | B => do_thing(), C => other() }         // Combine identical arms
```

## Diesel Schema Ownership (#1497)

**One `table!` source, one home: the `botschema` crate.** Every Diesel
`table!` / `joinable!` / `allow_tables_to_appear_in_same_query!` macro lives in
`botschema`; no other crate declares one. This closes the drift where `bots` was
declared 16×, `user_sessions` 12× and `users` 10×, with the same rows modelled
under mutually incompatible Rust types.

- ✅ Consume: `botschema = { workspace = true, features = ["people", "billing"] }`, then `use botschema::{bots, users};`
- ✅ Replacing a local `table!`: `pub use botschema::<table>;` — keeps `<crate>::schema::<table>::dsl` call sites working
- ❌ NEVER copy a `table!` block into a feature crate
- ❌ NEVER let a `#[derive(Queryable)]` struct and its `table!` disagree on a column's type

**Changing the schema:** migration → `cd botserver && diesel migration run` →
`diesel print-schema` → update the matching `botschema` module to match the real
DB → commit the migration and the `botschema` change together. See
`botschema/README.md` for the full walkthrough.

**Enforcement:** no automated guard exists. `table!` outside `botschema` is
caught in review; if you find one, move it and re-export.

## Absolute Prohibitions

- NEVER search the `/target` folder — it is binary compiled
- ❌ NEVER build in release mode for local development / server work — use debug builds. The **only** exception is the desktop packaging pipeline (`.github/workflows/release.yml`, version tags), which builds `--release` for the installers.
- ❌ NEVER run `cargo check` synchronously — always `nohup cargo check > ~/.cache/vibe/tmp/<crate>_check.log 2>&1 &`
- ❌ NEVER compile directly for production / copy binaries manually — ALWAYS push + CI/CD
- ❌ NEVER SSH into bot container to deploy binaries — CI workflow handles build, transfer, restart via alm-ci SSH
- ✅ ALWAYS push code to ALM → CI builds → CI deploys to bot container via SSH from alm-ci
- ✅ CI deploy path: alm-ci builds at `/opt/gbo/data/botserver/target/debug/botserver` → tar+gzip via SSH → `/opt/gbo/bin/botserver` on bot container → restart
- ❌ NEVER change git branches without explicit user approval
- ❌ NEVER use `panic!()`, `todo!()`, `unimplemented!()`
- ❌ NEVER use `Command::new()` directly — use `SafeCommand`
- ❌ NEVER return raw error strings to HTTP clients — use `log_and_sanitize`
- ❌ NEVER use `#[allow()]` — FIX the code; never add lint exceptions to `Cargo.toml`
- ❌ NEVER use `_` prefix for unused variables — DELETE or USE them; no unused imports or dead code
- ❌ NEVER use CDN links — all assets must be local
- ❌ NEVER create `.md` files without checking `botbook/` first
- ❌ NEVER comment out code — FIX it or DELETE it entirely

---

## Vibe Per-Project Databases (#1386)

Every Vibe project kind owns a **dedicated PostgreSQL database per environment** — dev work can never read or write production data:

| Kind | Production DB | Dev/test DB | Injection |
|------|---------------|-------------|-----------|
| **bot** | `bot_{branch}_{bot}` (lazy, `botcore/bot_database.rs`) | `bot_{branch}_{bot}_dev` via the `{bot}-dev` twin bot (automatic — the twin is a normal bot row) | per-bot pool |
| **apps** (node/python) | `app_{branch}_{slug}` | `app_{branch}_{slug}_dev` | `DATABASE_URL` in the VM `vibe-app.service` / proxy python unit (via persistent `/etc/gb-vibe/{unit}.env` EnvironmentFile). **ALM/CI-CD deploys:** the publish flow resolves the URL once (`publish.rs`) and carries it through `DeploymentRequest.database_url` → gateway → `app.service` (`gateway_runtime.rs` injects `Environment=DATABASE_URL=`); the gateway never invents one. |
| **website** | — (static) | — (static) | none |

- Naming: `botvibe/src/project_db.rs` (`ensure_project_database`, `drop_project_databases`); `_dev` suffix is **reserved** — manually created bots/apps may not end in `-dev` (`BotDatabaseManager::is_reserved_dev_bot_name`).
- Promotion copies **code only**; databases are never touched by promote/rollback.
- The DB dialog (`botui/ui/suite/vibe/vibe-dialog-db.js`) has a **dev/prod selector** sending `X-Db-Env: dev|production`; `botdatabase` handlers resolve the `_dev` twin database (created on demand) when `dev` is selected.
- Project delete/eviction drops both databases (`WITH (FORCE)`).

---

## File Size Limits — MANDATORY

**NEVER let a single file exceed 450 lines — split proactively at 350 lines.** When growing beyond:
1. Identify logical groups → 2. Create subdirectory module (`handlers/` Rust, `modules/` JS) → 3. Split by responsibility (`types.rs`, `handlers.rs`, `operations.rs`, `utils.rs`, `mod.rs`) → 4. Keep files focused → 5. Update `mod.rs` re-exports.

### JS Frontend Module Pattern (`botui/ui/suite/<app>/`)
```
<app>.html          # Loads modules via <script> tags
<app>.js.orig       # Original monolithic file (backup)
modules/
├── 01_state.js     # Config, state, constants
├── 02_render.js    # Rendering logic
├── 03_events.js    # Event handlers
└── 99_init.js      # Only DOMContentLoaded/init() call
```
- Plain `<script>` files (NOT ES modules) — functions globally visible via load order
- Ordered from lowest number to `99_init.js`; each module MUST start with `"use strict";`
- Naming: `{order}_{firstFunctionName}.js`

---

## Error Fixing Workflow

### Mode 1: OFFLINE Batch Fix (PREFERRED)
1. Read ENTIRE error list first → 2. Group errors by file → 3. For EACH file: view → fix ALL errors → write once → 4. Move to next file → 5. Repeat until all addressed → 6. **ONLY THEN** verify with build/diagnostics. **NEVER run cargo during fixing.**

### Mode 2: Interactive Loop
```
LOOP UNTIL (0 warnings AND 0 errors):
  Run diagnostics → pick file → read entire file → fix ALL issues → write once → verify → CONTINUE
```

### Streaming Build Rule
Do NOT wait for `cargo` to finish. As soon as the first errors appear, cancel the build, fix those errors immediately, re-run.

### Parallel & Non-Blocking Execution Philosophy
1. **NEVER WAIT** — long-running tools (cargo check/clippy/builds) run in background via `nohup`
2. **ALWAYS PARALLEL** — launch multiple independent checks simultaneously
3. **KEEP THINKING** — while processes run, analyze code, plan fixes, read files, write edits
4. **POLL LATER** — check background results when convenient, not immediately
5. **NEVER IDLE** — if a tool is running, start another task
6. **NEVER STOP THE LOOP** — drive autonomously until 0 warnings/0 errors or a genuine blocker

```bash
nohup cargo check -p botcore > ~/.cache/vibe/tmp/botcore_check.log 2>&1 &
nohup cargo check -p botserver > ~/.cache/vibe/tmp/botserver_check.log 2>&1 &
nohup cargo check -p botlib > ~/.cache/vibe/tmp/botlib_check.log 2>&1 &
# ... keep analyzing; later:
tail -50 ~/.cache/vibe/tmp/botcore_check.log
ps aux | grep 'cargo check' | grep -v grep
```
- ❌ Never run `cargo check` synchronously · ❌ never run only one check when several crates need verification
- ❌ never idle-wait · ❌ never stop mid-loop to ask "should I continue?"
- ❌ never fix errors one-by-one when a Python script can batch-fix (5+ same-pattern errors)
- ✅ logs to `~/.cache/vibe/tmp/` only · ✅ check running procs before launching (`ps aux | grep cargo`)
- ✅ kill stale procs before re-launching (`pkill -f "cargo check -p <crate>"`) · ✅ continue analysis while running

### Python Batch-Fix Scripts (5+ errors sharing a pattern)
Script: reads `~/.cache/vibe/tmp/<crate>_check.log` → parses file:line:col → applies regex fixes per file → writes all at once → reports. Save to `~/.cache/vibe/tmp/fix_*.py`, run `python3 ~/.cache/vibe/tmp/fix_*.py`.

**LLM-enabled scripts:** for semantic fixes use `openai` package with `DEV_LLM_URL`/`DEV_LLM_KEY` from `.env` (DEV-only keys, never committed). Script sends error + code context, LLM returns fixed code.

### Compilation — non-blocking, online coding

Compilation is allowed while fixing issues. Never block on a build.

- **Always stop all services before compiling** to free RAM; restart with
  `./restart.sh` before browser testing.
- **Default:** build the current runtime binaries in the background with output to
  `~/.cache/vibe/opencode/`; keep working on other issues while it runs and read the log later.
  The supported runtime batch builds the ten role binaries plus `botui` in one shared graph; `restart.sh` starts all ten role binaries together.
  Run only one such build at a time, and verify no existing `cargo`/`rustc` process before starting it.
- One build at a time; scoped `cargo check`/`cargo test` are permitted.
  `scripts/verify-rust-syntax.sh [base-ref]` is a quick syntax gate.
- CI on push to `main` (or `release.yml`) remains the authoritative type gate.

---

## Automatic Bot Testing Workflow

**When user says "test bot" — do this autonomously:**
1. **Ask** "What bot would you like to test today?" (do NOT assume a bot name)
2. **Get Drive credentials from Vault** (see [Drive & Vault Operations](#-drive--vault-operations--mandatory))
3. **Run restart.sh** — `nohup ./restart.sh > ~/.cache/vibe/tmp/restart.log 2>&1 &`
4. **Wait for bootstrap** — poll `curl -s http://localhost:8080/health` until 200 (up to 5 min)
5. **Find the bot** — `~/.cache/vibe/tmp/oc ls local/` (each bucket = `{bot}.gbai`)
6. **If bot not in drive, ask user** — do NOT copy from work dir. Ask: "Where can I get a copy of the .gbai to work on?"
7. **Verify bot loaded** — check botserver logs for `[drive_monitor]` confirming bot sync
8. **Start Firefox with remote debugging** if not running (see [Firefox CDP Testing](#-chrome-cdp-testing-9222))
9. **🚨 NEVER CLOSE THE BROWSER ITSELF** — at most 4 tabs open at once (4–6 windows max), one per active issue; recycle a finished issue's tab immediately
10. **Open tabs over CDP with Python** (Firefox on 9222; raw `http://127.0.0.1:9222/json` + WebSocket, no Playwright):
    ```python
    import json, urllib.request
    tabs = json.load(urllib.request.urlopen("http://127.0.0.1:9222/json/list"))
    # reuse a finished issue's tab when possible; otherwise
    urllib.request.urlopen("http://127.0.0.1:9222/json/new?http://localhost:3000/")
    # drive it over the tab's webSocketDebuggerUrl (Runtime.evaluate, Page.navigate)
    # ... interact ... DO NOT close the browser
    ```
11. **Test 3 use cases in separate tabs:**
    - Case 1 (Greeting): Send "Hello", check welcome TALK + suggestion buttons
    - Case 2 (Main service): message about main service, check data collection flow
    - Case 3 (Second service or pending items): second service or list pending items
12. **Verify responses** — `page.evaluate()` to capture last `.message.bot .bot-message`
13. **Screenshots** → `~/.cache/vibe/tmp/{bot}_case{N}_{before|after}.png`
14. **Report** — visual evidence + summary per case: messages sent, responses, suggestions

### Interactive Chat Testing — ONE STEP AT A TIME
**CRITICAL: NEVER batch-send messages.** Send one message, read the bot's response, analyze it, then decide the next message based on what the bot asks for.

```python
# STEP 1 (single execution): send ONE message, print response
await page.fill("#messageInput", "quero agendar um batizado")
await page.keyboard.press("Enter")
await asyncio.sleep(12)
r = await page.evaluate("""() => {
    const c = document.getElementById('messages');
    if (!c) return 'NONE';
    const bots = Array.from(c.children).filter(el => el.className.includes('bot'));
    return bots.length ? bots[bots.length-1].textContent.trim().substring(0,600) : 'NONE';
}""")
print(r)
```
Then analyze the output, type the next field the bot asks for, repeat until the tool is called or flow completes.
**NEVER:** ❌ pre-define all fields in a list/loop · ❌ send multiple fields without reading each response · ❌ assume what the bot will ask next — always read the actual response first.

**Key commands:**
```bash
curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health   # health check
# Vault credentials (always first) — see canonical block in Drive & Vault Operations
# Check botserver logs for errors
grep -E "ERROR|WARN|drive_monitor" botserver.log | tail -20
```

### Vibe Testing — REUSE the Same Project (VM disk space)
Each Vibe project raises its own Incus VM (`incus launch images:ubuntu/24.04`, see `botserver/crates/botvibe/src/vm_incus/`). Every new project spawns a fresh Ubuntu container that consumes host disk — repeated "New Project" runs during testing stack up VMs and can exhaust the disk (this machine hit **100% full**). **When testing Vibe, reuse an existing project instead of creating a new one.** Only create a new project when a clean, isolated VM is genuinely required, and clean up after: `incus delete --force <container>` (or reuse the VM). Before spawning more VMs check `df -h /` and `incus list`.

---

## Cloud SaaS Product Architecture (CRM + Default Bot)

Products live in the `botproducts` crate, NOT in CRM. They share the `org_id`/`bot_id`/`branch_id` scope but are separate domains with no FK between them.

**Products are scoped by `branch_id`.** `get_bot_context()` at `botproducts/src/lib.rs:33` resolves to `branch_id = Uuid::nil()` in global SaaS admin mode, or the org's real branch after signup.

### Feature Gates & Dependency Chain
| Feature | Enables | Effect |
|---------|---------|--------|
| `people` | CRM (contacts, tickets, leads) | `botcrm` crate |
| `billing` | Product CRUD routes | `botproducts` crate |
| `saas` | seeding + cloud API + subscriptions | includes `billing` + `botproducts` |

Chain: `saas` → `billing` → `botproducts`

### Product Seeding (idempotent)
`botproducts::seed::seed_default_products(conn, branch_id)` triggered at:
1. **Server init** (`init.rs:269`): once with `Uuid::nil()` (global catalog — visible to all orgs before signup)
2. **Org signup** (`botcloud/api.rs:376`): with the new org's `branch_id` (dedicated product scope)

Seeded products (all `stock_quantity: -1` / unlimited):

| Category | SKUs | product_type |
|----------|------|-------------|
| Plans | `free`($0), `shared`($3.99), `private-cloud`(custom) | `plan` |
| VMs | `vps-small`($9.99), `vps-medium`($19.99), `vps-large`($39.99) | `infrastructure` |
| GPU | `gpu-basic`($39.99), `gpu-advanced`($99.99) | `infrastructure` |
| Storage | `storage-50gb`($9.99), `storage-200gb`($29.99), `storage-1tb`($99.99) | `infrastructure` |
| Comms | `number-local`($5.99), `number-tollfree`($9.99), `domain-com`($21.99/yr), `domain-org`($19.99/yr) | `communication` |
| LLM Tokens | `llm-1m`($9.99), `llm-10m`($79.99) | `llm-tokens` |

### `get_default_bot` Resolver
Determines which bot's product scope to use. Default bot = SaaS backend (super admin logs in via port 3000, sees CRM/products/clients/billing; Store/Plans pages on port 4000 read the same scope).

- **SaaS active** (`Some(|_c| (nil, "default"))`): queries use `branch_id = Uuid::nil()` — seeded products globally visible
- **SaaS inactive** (`None`): **known bug** — handlers return `None` prematurely → empty grids

All crates MUST use `Some(...)` when the corresponding feature is active:

| Crate | Feature | get_default_bot | File/line |
|-------|---------|-----------------|-----------|
| `botproducts` | `billing` | `Some(\|_c\| (nil, "default"))` | `server.rs:379` |
| `bottickets` | `tickets` | `Some(\|_c\| (nil, "default"))` | `server.rs:387` |
| `botpeople` | `people` | `Some(\|_c\| (nil, "default"))` | `server.rs:397` |
| `botattendant` | `attendant` | `Some(\|_c\| (nil, "default"))` | `server.rs:409` |
| `botworkspaces` | `workspaces` | `Some(\|_c\| (nil, "default"))` | `server.rs:371` |

**⚠️ IMPORTANT:** Do not confuse with `get_default_bot` in `botcloud` (signup) — there the closure returns the first active bot (`query_first_bot`) for per-org scoping. In suite/admin we use `(nil, "default")` for the global default bot scope.

**Bug history:** ProductsState had `get_default_bot: None` for weeks after module refactoring (jun/2026); other crates correctly used `Some(|_c| (nil, "default"))`. Fix: same pattern in `products_routes` at `server.rs:379-380`. Implementation: `botproducts/src/lib.rs:33-45`.

### Product Routes
- **REST API** (`/api/products/*`): CRUD for items, services, categories, price-lists, stock, stats, low-stock
- **HTMX fragments** (`/api/ui/products/*`): grids/tables for items, services, pricelists, stats, search

### Cloud Pages That Display Products
| Page | Path | Shows |
|------|------|-------|
| Store | `botui/ui/cloud/store.html` | Full catalog (hardcoded + API overlay) |
| Plans | `botui/ui/cloud/plans.html` | Plan grid from API |
| Offers | `botui/ui/cloud/offers.html` | Bundles |
| Dashboard | `botui/ui/cloud/dashboard.html` | Current plan + usage |
| Signup | `botui/ui/login/signup.html` (port 5000) | Plan selector |

### Important LLM Rules
- **NEVER create a separate admin products HTML page** — products show through existing Store/Plans/Dashboard pages
- **Products are NOT CRM entities** — same scope, separate tables, no FK relationship
- **Seeding is idempotent** — checks `products::table.filter(branch_id)` before inserting
- **Default bot with nil UUID** is a global fallback; in production SaaS, `query_first_bot` finds the real active bot

### Cloud Domain Architecture
| Domain | Port | Serves | Notes |
|--------|------|--------|-------|
| `pragmatismo.com.br` | Caddy → 4000 | Landing + Cloud store/Plans | Static landing + cloud UI via botui |
| `cloud.generalbots.org` | Caddy → 4000 | Cloud dashboard, store, plans | Same botui cloud server, different proxy route |
| `chat.generalbots.org` | Caddy → 8080 | Bot API, WebSocket | Proxied directly to botserver |
| `login.generalbots.org` | Caddy → 5000 | Login, signup | Botui login server |

**Store page** (`/store` or `/cloud/store`): served by botui on port 4000 (`botui/ui/cloud/store.html`); loads products via `GET /api/catalog/products` (public). If the API is offline, `calc.js` uses local estimates (fallback).

> **Important:** Products are seeded by `branch_id`. Global catalog (SAAS) uses `branch_id = nil`. On signup a new branch is created and products seeded for it — each organization sees its own product set.

---

---

## Adding New Features Workflow

### Step 1: Plan
**Understand:** What problem does this solve? Which module owns it? What data structures? Security implications?
**Design checklist:** fits existing patterns? migrations? new API endpoints? affects existing features? error cases?

### Step 2: Implement (pattern)
1. **Types** in `botlib/src/models/` (one module per domain) if shared across crates (`#[derive(Debug, Clone, Serialize, Deserialize)]`)
2. **Migration** `botserver/migrations/{version}-{feature_name}/up.sql`, following the existing numbering (`6.8.9-browser-audit`) (`id UUID PRIMARY KEY DEFAULT gen_random_uuid()`, `created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()`)
3. **Diesel model** in `botserver/crates/botcore/src/shared/models/core.rs` (`#[derive(Queryable, Insertable)] #[diesel(table_name = ...)]`)
4. **Business logic** `pub async fn create_feature(state: &AppState, ...) -> Result<NewFeature, Error>`
5. **API endpoint** in `botserver/src/main_module/routes/` (handler with `Extension<Arc<AppState>>` + `Json` payload, registered next to its siblings)

**Security checklist:** input validation (`sanitize_identifier`) · auth required? · authorization checks? · rate limiting? · errors sanitized (`log_and_sanitize`)? · no `unwrap()`/`expect()`?

### Step 3: Add BASIC Keyword (if applicable)
`botserver/src/basic/keywords/new_feature.rs` — register via `engine.register_custom_syntax([...], true, move |context, inputs| ...)`. Bridge async → sync context with an `mpsc` channel + `std::thread::spawn` + `tokio::runtime::Builder::new_current_thread().enable_all()` + `rt.block_on(...)`, then `match result { Ok(f) => Ok(Dynamic::from(f.name)), Err(e) => Err(...) }`. Register with `if let Err(e) = ... { log::error!(...) }` — no `.expect()`.

### Step 4: Test
```bash
diesel migration run
./restart.sh
curl -X POST http://localhost:8080/api/features -H "Content-Type: application/json" -d '{"name": "test"}'
# create test.bas in /opt/gbo/data/testbot.gbai/testbot.gbdialog/ with: NEW_FEATURE "test"
tail -f botserver.log | grep -i "new_feature"
```
Integration test in `bottest/tests/new_feature_test.rs` (`#[tokio::test]`).

### Step 5: Expose the feature to the LLM (UI + API automation)
Every new/changed feature must be reachable by the LLM through **one of the two unified surfaces** — there is NO other way for chat/WhatsApp to act:

| Surface | Mechanism | Where it is registered |
|---------|-----------|------------------------|
| **UI/web** (desktop app) | `__ui_plan__` plans actions over apps; frontend calls REST endpoints directly | `ui_automation_instructions()` (ui_plan.rs) reads the app registry `all_apps()` (src/apps/registry.rs) — add/update the `AppDefinition` there with `id`, `title`, `description` and list the apps it can drive |
| **Chat/WhatsApp** (WS) | LLM uses BASIC keywords (`SEND MAIL`, `CREATE FILE`, …), `CALL "tool"` scripts, MCP tools via `.mcp.json`; raw REST is NOT reachable from chat | prompt files `PROMPT.md` / `PROMPT-{CHANNEL}.md` (load_system_prompt_for_channel in src/core/bot/ws/message.rs), `.mcp.json` in the bot's `.gbdialog/`, keyword registration |

Requirements when adding/changing an endpoint or feature:
1. **Register in the command catalog** so the LLM knows the call surface without a giant system prompt — add the endpoint to the compact catalog (api command catalog) with method, path, params, and the JSON it returns; never hardcode full schemas in prompts.
2. **UI features** must appear in `ui_automation_instructions()` (web channel only) so `__ui_plan__` can orchestrate them.
3. **Seed demo data** via `botsampledata` so the feature works end-to-end on a fresh drive (e.g. CSVs for cashflow imports, `billing_tax_rates` rows, sample product with `tax_rate`).
4. **Structured, summarized responses**: machine-readable JSON over prose — the LLM turns the JSON into user-facing text/visuals (e.g. diagnosis must return summary + detail, NOT generated markdown files).
5. If the feature is reachable only through an HTTP endpoint AND needs to be answerable in chat, register it in the **api command catalog** (declarative entry executed backend-side, results fed back to the LLM) — do not add a new BASIC keyword unless the operation is a chat-native primitive.
6. **RBAC-aware exposure:** mark admin-only capabilities (`admin_only: true` on the command, or a row in `rbac_api_permissions` for endpoint prefixes). The catalog filters admin-only entries for non-admin users via `resolve_user_role` — the injected manifest shortens per role, and the executor enforces the same rule server-side. Never rely on prompt text alone for authorization.

### Step 6: Document
Add to the matching chapter under `botbook/src/` if user-facing; module README if developer-facing; inline comments; update API docs. Follow `botbook/STYLE.md` (checked by `python3 scripts/botbook_style.py --check`) for paths, titles, nav depth and `Related` links.

### Step 7: Commit & Deploy
```bash
git add .
git commit -m "feat: Add NEW_FEATURE keyword

- Adds new_features table with migrations
- Implements create_feature business logic
- Adds NEW_FEATURE BASIC keyword
- Includes API endpoint at POST /api/features
- Tests: Unit tests + integration test"
git push alm main
git push origin main
```

---

## Testing Strategy

- **Unit tests:** per-crate `tests/` or inline `#[cfg(test)]`; naming `test_` prefix; run `cargo test -p <crate>`
- **Server unit tests** run with `cargo test -p botserver --bin botserver --lib` to cover the launcher and shared HTTP runtime. Use `cargo test -p botserver --lib route_contract` for the route tests.
- **Integration tests:** `bottest/` crate — full workflows across crates; run `cargo test -p bottest`
- **Tenant isolation regression suite:** `bottest/tests/integration/tenant_isolation.rs` — MUST stay green; guards drive/CRM/product tenant scoping (#1387, #1388, #1389). Run `cargo test -p bottest --features integration tenant_isolation` before touching any tenant/bucket/org-scoped handler.
- **Coverage goals:** critical paths 80%+ · ALL error paths tested · all security guards tested

### WhatsApp Integration Testing
1. Build with feature: `cargo check -p botserver --features whatsapp`
2. Bot secrets in Vault: `secret/gbo/00000000-0000-0000-0000-000000000000/{bot_id}/whatsapp` (whatsapp-api-key, whatsapp-verify-token, whatsapp-phone-number-id, whatsapp-business-account-id)
3. Use localtunnel (lt) as reverse proxy; check message storage:
   `psql -h localhost -U postgres -d botserver -c "SELECT * FROM messages WHERE bot_id = '<bot_id>' ORDER BY created_at DESC LIMIT 5;"`

---

## Debugging Rules

### CRITICAL ERROR HANDLING RULE
**STOP EVERYTHING WHEN ERRORS APPEAR.** When ANY error appears in logs during startup or operation:
1. **IMMEDIATELY STOP** — don't continue other tasks → 2. **IDENTIFY** the error + context → 3. **FIX** the root cause, not symptoms → 4. **VERIFY** resolution → 5. **ONLY THEN CONTINUE**. Never ignore or work around errors. **NEVER restart servers to "fix" errors — FIX THE ACTUAL PROBLEM.**

### Log Locations
| Component | Log File | What's Logged |
|-----------|----------|---------------|
| **botserver** | `botserver.log` | API requests, errors, script execution, **client navigation events** |
| **botui** | `botui.log` | UI rendering, WebSocket connections |
| **drive_monitor** | botserver logs, `[drive_monitor]` prefix | File sync, compilation |
| **client errors** | botserver logs, `CLIENT:` prefix | JavaScript errors, navigation events |

### Bug Fixing Workflow
1. **Reproduce & diagnose:** `grep -E " E | W " botserver.log | tail -20`; trace data flow backwards (UI → API → DB → cache), check logs at each layer.
   - *Example "Suggestions not showing":* check frontend requests (`grep "GET /api/suggestions"`), cache keys (`valkey-cli --scan --pattern "suggestions:*"`), generation (`grep "ADD_SUGGESTION"`), key format (`grep "Adding suggestion to Redis key"`).
2. **Find the code:** `grep -r "<keyword>" --include="*.rs"`; check `mod.rs` structure and related functions.
3. **Fix minimal changes:** wrong variable? (e.g. `user_id` vs `bot_id`) missing validation? race condition? config issue?
   ```rust
   // ❌ BAD: rewrite whole function  ✅ GOOD: fix only the bug
   - let key = format!("suggestions:{}:{}", user_session.user_id, session_id);
   + let key = format!("suggestions:{}:{}", user_session.bot_id, session_id);
   ```
   Search for similar bugs: `grep -n "user_session.user_id" botserver/src/basic/keywords/add_suggestion.rs`
4. **Test locally:** `cargo check -p botserver` → `./restart.sh` → trigger bug scenario in browser → check logs.
5. **Commit & deploy:**
   ```bash
   cd botserver && git add <file> && git commit -m "Fix: ..." 
   git push alm main && git push origin main
   cd .. && git add botserver && git commit -m "Update botserver: <desc>" && git push alm main && git push origin main
   ```
   ALM push triggers CI/CD; wait ~10 min for build + deploy; service auto-restarts; test in production after deployment.
6. **Document:** add to AGENTS-PROD.md if production-relevant (symptom, diagnosis, fix, prevention); update code comments.
   ```rust
   // Redis key format: suggestions:bot_id:session_id — must use bot_id (not user_id)
   ```

---

## Frontend & Performance Standards

### Design System — MANDATORY for every UI
`DESIGN-SYSTEM.md` (repo root) is the single source of truth for the visual language of **every** UI in General Bots — suite apps, cloud pages, login, assistant, splash and desktop shell. Every HTML/CSS change MUST respect it:

- All colors, spacing, radii, shadows, motion, typography and layers come from the `--id-*` identity tokens in `botui/ui/suite/identity/tokens.css`. Never hardcode a color/font/radius/shadow in HTML or CSS; use the token (or `var(--id-…, fallback)` only where the token is intentionally optional).
- **Themes:** the default theme (`botui/ui/suite/public/themes/default.css`) must be identical to `DESIGN-SYSTEM.md`. Other themes change **only the accent color** (`--id-accent`, `--id-accent-hover`, `--id-accent-text`, `--id-accent-soft`, `--id-accent-glow`, `--id-on-accent`); identity neutrals, typography, spacing, radii, shadows and motion stay identical. No theme may introduce its own layout or component look.
- Local fonts only (`botui/ui/suite/identity/fonts.css`); inline local icons; no CDN, no external font or sprite file.
- `--id-focus` is a box-shadow token — use it as `box-shadow: var(--id-focus)`, never as an `outline` color.
- Any new token must be added to `DESIGN-SYSTEM.md` **and** to `tokens.css` (both light and dark blocks) in the same commit.
- i18n still applies: visual changes must never add hardcoded user-facing strings — use `data-i18n` / `data-i18n-*` in HTML and `gbT()` in JS, with all locale catalogs updated.

### HTMX-First Approach
Use HTMX to minimize JavaScript; server returns HTML fragments, not JSON; use `hx-get`, `hx-post`, `hx-target`, `hx-swap`; WebSocket via htmx-ws extension.

### Local Assets Only — NO CDN
```html
<!-- ✅ CORRECT --> <script src="js/vendor/htmx.min.js"></script>
<!-- ❌ WRONG -->  <script src="https://unpkg.com/htmx.org@1.9.10"></script>
```

### Binary Size Optimization
Release profile: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`. Weekly: `cargo tree --duplicates`, `cargo machete` (remove unused deps), `cargo audit`. Use `default-features = false` and opt-in features.

### Linting & Code Quality
Clippy: MUST pass `cargo clippy --workspace` with **0 warnings**. No `#[allow(clippy::...)]` — FIX the code.

### Technical Debt Watch
Error-handling debt (`unwrap`/`expect` in production), performance debt (excessive `clone()`/`to_string()`), file size debt (>450 lines).

---

## Continuation Prompt (new sessions)

```
Continue on gb/ workspace. Follow AGENTS.md strictly:
1. Launch background checks: nohup cargo check -p <crate> > ~/.cache/vibe/tmp/<crate>_check.log 2>&1 &
2. While compiling: read files, analyze code, plan fixes
3. Poll results when convenient: tail ~/.cache/vibe/tmp/<crate>_check.log
4. Fix ALL warnings and errors - NO #[allow()] attributes
5. Delete unused code, don't suppress warnings
6. Remove unused parameters, don't prefix with _
7. Replace ALL unwrap()/expect() with proper error handling
8. Re-launch checks in background after fixes
9. Loop until 0 warnings, 0 errors
10. Refactor files >450 lines
```

**Memory & Main Directives:** LOOP AND COMPACT UNTIL 0 WARNINGS — MAXIMUM PRECISION. 0 warnings · 0 errors · trust project diagnostics · respect all rules · no `#[allow()]` · real code fixes only.
**Remember:** OFFLINE FIRST · BATCH BY FILE · WRITE ONCE · VERIFY LAST · NEVER BLOCK (nohup &) · ALWAYS PARALLEL · DELETE DEAD CODE · GIT WORKFLOW: ALWAYS push to ALL repositories (github, pragmatismo).

---

## Deploy in Prod Workflow

### CI/CD Pipeline (Primary Method)
1. **Push to ALM** (triggers CI/CD):
   ```bash
   cd botserver
   git push alm main
   git push origin main
   cd ..
   git add botserver
   git commit -m "Update botserver: <description>"
   git push alm main
   git push origin main
   ```
2. **Wait for CI programmatically** (ALM at port **4747**, NOT 3000; runner in container alm-ci):
   ```bash
   ALM_URL="http://<ALM_HOST>:4747"
   REPO="GeneralBots/BotServer"
   MAX_WAIT=600; ELAPSED=0
   while [ $ELAPSED -lt $MAX_WAIT ]; do
     STATUS=$(curl -sf "$ALM_URL/api/v1/repos/$REPO/actions/runs?per_page=1" | python3 -c "import sys,json; runs=json.load(sys.stdin); print(runs[0]['status'] if runs else 'unknown')")
     if [ "$STATUS" = "completed" ] || [ "$STATUS" = "failure" ] || [ "$STATUS" = "cancelled" ]; then
       echo "CI finished with status: $STATUS"; break
     fi
     echo "CI status: $STATUS (waiting ${ELAPSED}s...)"; sleep 15; ELAPSED=$((ELAPSED + 15))
   done
   # Alt 1: ssh <PROD_HOST> "sudo incus exec alm-ci -- tail -20 /opt/gbo/logs/forgejo-runner.log"
   # Alt 2: ssh <PROD_HOST> "sudo incus exec system -- stat -c '%y' /opt/gbo/bin/botserver"  (after sleep 240)
   ```
3. **Restart in prod** after binary updates:
   ```bash
   ssh -o StrictHostKeyChecking=no -o ConnectTimeout=10 <PROD_HOST> "sudo incus exec system -- pkill -f botserver || true"
   sleep 2
   ssh -o StrictHostKeyChecking=no -o ConnectTimeout=10 <PROD_HOST> "sudo incus exec system -- bash -c 'cd /opt/gbo/bin && RUST_LOG=info nohup ./botserver --noconsole > /opt/gbo/logs/stdout.log 2>&1 &'"
   ```
 4. **Verify deployment:** wait ~2 min for bootstrap → `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` (via `sudo incus exec system`) → `tail -30 /opt/gbo/logs/stdout.log`.

### Manual Deploy (CI offline — see `~/.prod` for credentials)

When the alm-ci runner is offline, deploy manually (documented in `~/.prod` — read it from home, never commit it):

```bash
PASS=$(grep "^SRV1_PASS=" ~/.prod | cut -d= -f2-)
# 1. Transfer binary via gzip pipe (fast, no scp of 228MB raw)
gzip -c target/debug/botserver | sshpass -p "$PASS" ssh root@<SRV1_HOST> 'gunzip > /opt/gbo/bin/botserver.new'
# 2. STOP the service BEFORE replacing the binary ("text file busy" otherwise)
sshpass -p "$PASS" ssh root@<SRV1_HOST> "sudo incus exec bot -- systemctl stop botserver && \
  sudo incus file push /opt/gbo/bin/botserver.new bot/opt/gbo/bin/botserver && \
  sudo incus exec bot -- bash -c 'chmod +x /opt/gbo/bin/botserver && systemctl start botserver'"
# 3. Verify: sudo incus exec bot -- curl -s http://localhost:5858/health
```

**Gotchas learned (2026-08 session):**
- **Stop before push** — `incus file push` over a running binary fails with `text file busy`.
- **Vault sealed blocks bootstrap** — botserver retries forever ("Database pool creation failed … connection refused"); the old binary keeps working because credentials are cached in memory. Unseal: pull keys from the vault container `init.json`, run 3× `vault operator unseal <key>` with `VAULT_SKIP_VERIFY=true` (progress must reach 3/3; do it in one SSH session to keep the nonce, and DON'T chain the unseal with a failing SQL statement — a transaction rollback discards the group insert).
- **BotUI static files** — prod serves from `/opt/gbo/bin/ui/` (botui WorkingDirectory); push files there, NO botui restart needed (ServeDir reads per request).
- **JWT secret stability** — `saas_jwt_secret` is persisted into `conf/system/directory_config.json` (`resolve_saas_jwt_secret`); once set, cloud tokens survive botserver restarts. If the file lacks it, the old code generated a random UUID per boot → all tokens invalid after every restart.
- **Cloud login MUST verify passwords** — `handle_login` issues a token ONLY after Zitadel v2 sessions check (or the dev `admin-credentials.json` fallback with matching password). Never fall back to an unverified `crm_contacts` row. JWT `sub` = the Zitadel user id (resolve via `GET /v2/sessions/{sessionId}` → `session.factors.user.id` — NOT `userId`).
- **Chat admin sessions** — `/api/auth` accepts the cloud JWT (HMAC verified with the SaaS secret); the chat page captures `?token=` from the login redirect into `localStorage` (`chat-init.js`) and sends it. RBAC: `resolve_user_role` checks `rbac_user_groups` → group name containing "admin"; the user must exist in `users` (FK) with id = `UUIDv5("zitadel:{zitadel_user_id}")`.
- **Admin-only suggestions/tools** — gate in `start.bas` with `IF role = "admin" THEN … USE TOOL … / ADD SUGGESTION … END IF` (the `ROLE`/`role` scope variable comes from `resolve_user_role`); `tool_exec` only runs tools associated with the session.
- **prod DB cleanup** — Drive-discovered orgs get `cloud_workspaces` rows auto-created by `drive_monitors` (migration 6.5.31 adds a unique index on `branch_id`); older prod had a NON-unique index → `ON CONFLICT (branch_id)` fails → `ensure_cloud_workspace` falls back to select-then-upsert.
- **Always run the botserver via systemctl** inside the container (`sudo incus exec bot -- systemctl restart botserver`); health at `http://localhost:5858/health`.

### Production Container Architecture
| Container | Service | Port | Notes |
|-----------|---------|------|-------|
| bot / system | BotServer + Valkey | 5858/8080 | Main API + cache |
| vault | Vault | 8200 | Secrets (isolated) |
| tables | PostgreSQL | 5432 | Database |
| cache | Valkey | 6379 | Cache |
| drive | OtterIO | 9000/9100 | Object storage |
| directory | Zitadel | 9000 | Identity provider |
| meet | LiveKit | 7880 | Video conferencing |
| vectordb | Qdrant | 6333 | Vector database |
| llm | llama.cpp | 8081 | Local LLM |
| email | Stalwart | 25/587 | Mail server |
| alm | Forgejo | 4747 | Git server (NOT 3000!) |
| alm-ci | Forgejo Runner | - | CI runner |
| proxy | Caddy | 80/443 | Reverse proxy |
| dns | CoreDNS | 53 | DNS resolution |

**Important:** ALM (Forgejo) listens on port **4747**, not 3000. Runner token stored in `action_runner_token` table in `PROD-ALM` database.

### CI Runner Troubleshooting
| Symptom | Cause | Fix |
|---------|-------|-----|
| Runner not connecting | Wrong ALM port (3000 vs 4747) | Use port 4747 in runner registration |
| `registration file not found` | `.runner` missing/wrong format | Re-register: `forgejo-runner register --instance http://<ALM_HOST>:4747 --token <TOKEN> --name gbo --labels ubuntu-latest:docker://node:20-bookworm --no-interactive` |
| `unsupported protocol scheme` | `.runner` wrong JSON format | Delete `.runner` and re-register |
| `connection refused` to ALM | iptables blocking or ALM down | `sudo incus exec alm -- ss -tlnp \| grep 4747` |
| CI not picking up jobs | Runner not registered or labels mismatch | Check runner labels match workflow `runs-on` field |

### CI/CD (Forgejo Runner) details
- Config `/opt/gbo/bin/config.yaml` · init `/etc/systemd/system/alm-ci-runner.service` (runs as `gbuser`, NOT root)
- Logs `/opt/gbo/logs/out.log`, `/opt/gbo/logs/err.log` · auto-start via systemd
- Runner user `gbuser` (uid 1000) — all `/opt/gbo/` owned by `gbuser:gbuser`
- sccache at `/usr/local/bin/sccache` (`RUSTC_WRAPPER=sccache` in workflow) · workspace `/opt/gbo/data/` (NOT `/opt/gbo/ci/`)
- Cargo cache `/home/gbuser/.cargo/` · rustup `/home/gbuser/.rustup/` · SSH keys `/home/gbuser/.ssh/id_ed25519`
- Deploy: CI builds binary → tar+gzip via SSH → `/opt/gbo/bin/botserver` on bot container

---

## Production Operations Guide

### CRITICAL SAFETY RULES
1. **NEVER modify iptables rules without explicit confirmation** — always confirm exact rules, source IPs, ports, destinations before applying
2. **NEVER touch the PROD project without asking first** — no changes to production services/configs/containers without user approval
3. **ALWAYS backup files to `~/.cache/vibe/tmp/` before editing** — `cp /path/to/file ~/.cache/vibe/tmp/$(basename /path/to/file).bak-$(date +%Y%m%d%H%M%S)`

### Infrastructure Overview
Ubuntu LTS host · **Incus** containers (never LXC/LXD directly) · Base `/opt/gbo/` · Data `/opt/gbo/data` · Bin `/opt/gbo/bin` · Conf `/opt/gbo/conf` · Logs `/opt/gbo/logs`

### Container Management
```bash
sudo incus list                                    # list all
sudo incus start|stop|restart <container>
sudo incus exec <container> -- bash                # exec into
sudo incus log <container> [--show-log]            # view logs
sudo incus file pull <container>/path /local/dest  # file ops
sudo incus file push /local/src <container>/path
sudo incus snapshot create <container> pre-change-$(date +%Y%m%d%H%M%S)   # snapshot before changes
```

### Service Management (inside container)
```bash
sudo incus exec <container> -- pgrep -a <process-name>          # check running
sudo incus exec <container> -- systemctl restart <service>      # restart
sudo incus exec <container> -- journalctl -u <service> -f       # follow logs
sudo incus exec <container> -- ss -tlnp                         # listening ports
```

### Quick Health Check
```bash
sudo incus list --format csv
for c in dns proxy tables system email alm alm-ci drive; do
  echo -n "$c: "
  sudo incus exec $c -- pgrep -a $(case $c in
    dns) echo "coredns";; proxy) echo "caddy";; tables) echo "postgres";;
    system) echo "botserver";; email) echo "stalwart";;
    alm) echo "forgejo";; alm-ci) echo "runner";; drive) echo "otterio";;
    esac) >/dev/null && echo OK || echo FAIL
done
```

### Network & NAT
External ports DNAT'd to container IPs via iptables; rules in `/etc/iptables.rules`.
**Critical pattern** — always use external interface to avoid loopback issues:
```
-A PREROUTING -i <external-iface> -p tcp --dport <port> -j DNAT --to-destination <container-ip>:<port>
```

**Typical port map:** 53 DNS · 80/443 HTTP(S) via Caddy · 5432 PostgreSQL (restricted) · 993 IMAPS · 465 SMTPS · 587 SMTP Submission · 25 SMTP (often blocked) · 4747 Forgejo (behind proxy) · 9000 OtterIO API (internal) · 8200 Vault (isolated)

**Network diagnostics:**
```bash
sudo iptables -t nat -L -n | grep DNAT            # NAT rules
sudo incus exec <container> -- ping -c 3 8.8.8.8  # connectivity
sudo incus exec <container> -- dig <domain>       # DNS resolution
nc -zv <container-ip> <port>                      # port connectivity
```

### Key Service Operations
| Service | Config | Key facts |
|---------|--------|-----------|
| **DNS (CoreDNS)** | `/opt/gbo/conf/Corefile` | Zones `/opt/gbo/data/<domain>.zone`; test `dig @<dns-container-ip> <domain>` |
| **Database (PostgreSQL)** | `/opt/gbo/data` | Backup `pg_dump -U postgres -F c -f ~/.cache/vibe/tmp/backup.dump <dbname>`; Restore `pg_restore -U postgres -d <dbname> ~/.cache/vibe/tmp/backup.dump` |
| **Email (Stalwart)** | `/opt/gbo/conf/config.toml` | DKIM: TXT records `selector._domainkey.<domain>` |
| **Proxy (Caddy)** | `/opt/gbo/conf/config` | Backup before edit; `caddy validate --config`; `caddy reload --config` |
| **Storage (OtterIO/Drive)** | `/opt/gbo/data` | Console behind proxy; internal API `http://127.0.0.1:9100` (dev stack); buckets `{botname}.gbai`; creds in Vault `secret/gbo/drive` |
| **Bot System** | `/opt/gbo/bin/botserver` | BotServer + Valkey (port 6379) |

**Email recovery from crash:**
```bash
sudo incus exec email -- /opt/gbo/bin/stalwart -c /opt/gbo/conf/config.toml --help   # config validation
sudo incus exec email -- cat /opt/gbo/logs/stderr.log                                # error logs
# restore from snapshot if config corrupted:
sudo incus snapshot list email && sudo incus copy email/<snapshot> email-temp
sudo incus start email-temp
sudo incus file pull email-temp/opt/gbo/conf/config.toml ~/.cache/vibe/tmp/config.toml
sudo incus file push ~/.cache/vibe/tmp/config.toml email/opt/gbo/conf/config.toml
```

**Drive credentials from Vault (prod variant):**
```bash
export VAULT_ADDR=https://localhost:8200
export VAULT_CACERT=${WORKSPACE}/botserver-stack/conf/system/certificates/ca/ca.crt
export VAULT_TOKEN=$(cat ~/.cache/vibe/tmp/vault-token-gb 2>/dev/null || grep VAULT_TOKEN ${WORKSPACE}/.env | cut -d= -f2)
VAULT_BIN=${WORKSPACE}/botserver-stack/bin/vault/vault
DRIVE_ACCESSKEY=$($VAULT_BIN kv get -field=accesskey secret/gbo/drive)
DRIVE_SECRET=$($VAULT_BIN kv get -field=secret secret/gbo/drive)
DRIVE_PORT=$($VAULT_BIN kv get -field=port secret/gbo/drive)
```

**oc usage (install to `~/.cache/vibe/tmp/`, never repo root):**
```bash
curl -sL https://github.com/soulteary/oc/releases/download/RELEASE.2026-11-25T20-30-01Z/oc-RELEASE.2026-11-25T20-30-01Z-linux-amd64.tar.gz -o ~/.cache/vibe/tmp/oc.tar.gz && tar -xzf ~/.cache/vibe/tmp/oc.tar.gz -C ~/.cache/vibe/tmp oc && chmod +x ~/.cache/vibe/tmp/oc
~/.cache/vibe/tmp/oc alias set local http://127.0.0.1:${DRIVE_PORT} ${DRIVE_ACCESSKEY} ${DRIVE_SECRET} --api s3v4
~/.cache/vibe/tmp/oc ls local/                                     # list bot buckets
~/.cache/vibe/tmp/oc ls local/{botname}.gbai/{botname}.gbkb/docs/  # list KB files
~/.cache/vibe/tmp/oc cp /path/to/file.xlsx local/{botname}.gbai/{botname}.gbkb/docs/   # upload KB
~/.cache/vibe/tmp/oc mb local/testbot.gbai && ~/.cache/vibe/tmp/oc cp start.bas local/testbot.gbai/testbot.gbdialog/start.bas  # new bot
```

**Vault secret paths:** `secret/gbo/drive` (accesskey, secret, host, port) · `secret/gbo/tables` · `secret/gbo/cache` · `secret/gbo/directory` · `secret/gbo/llm` · `secret/gbo/vectordb` · `secret/gbo/alm` · `secret/gbo/email` · `secret/gbo/meet` · `secret/gbo/encryption`

### Backup & Recovery
```bash
sudo incus snapshot list <container>                        # list snapshots
sudo incus copy <container>/<snapshot> <container>-restored # restore
sudo incus start <container>-restored
sudo incus file pull <container>/<snapshot>/path/to/file .  # pull from snapshot w/o starting
```
Backup scripts: host config `/opt/gbo/bin/backup-local-host.sh` · remote S3 `/opt/gbo/bin/backup-remote.sh`

### Troubleshooting
```bash
# Container won't start
sudo incus list && sudo incus info <container>
sudo incus log <container> --show-log
sudo incus start <container> -v
# Service not running
sudo incus exec <container> -- pgrep -a <process>
sudo incus exec <container> -- ss -tlnp | grep <port>
sudo incus exec <container> -- tail -50 /opt/gbo/logs/stderr.log
# Email delivery issues
sudo incus exec email -- pgrep -a stalwart
nc -zv <email-ip> 993; nc -zv <email-ip> 465; nc -zv <email-ip> 587
dig TXT <selector>._domainkey.<domain>
sudo incus exec email -- tail -100 /opt/gbo/logs/email.log
```

### Maintenance
```bash
# Update container
sudo incus stop <container>
sudo incus snapshot create <container> pre-update-$(date +%Y%m%d)
sudo incus exec <container> -- apt update && apt upgrade -y
sudo incus start <container>
# Disk space
df -h /
sudo btrfs filesystem df /var/lib/incus
sudo incus exec <container> -- find /opt/gbo/logs -name "*.log.*" -mtime +7 -delete
```

### Container Tricks & Optimizations
```bash
# Resource limits
sudo incus config set <container> limits.cpu 2
sudo incus config set <container> limits.memory 4GiB
sudo incus config device set <container> root size 20GiB
# Profiles
sudo incus profile list
sudo incus profile add <container> <profile>
sudo incus copy <source> <target> --ephemeral
# Network optimization
sudo incus config device add <container> eth0 nic nictype=bridged parent=<bridge>
sudo incus config set <container> raw.lxc "lxc.net.0.ipv4.address=<ip>"
# Quick clone for testing
sudo incus snapshot create <container> test-base
sudo incus copy <container>/test-base <container>-test && sudo incus start <container>-test
# ... test safely ... then stop + delete
```

---

## Desktop-Local Edition (Chat + Drive)

A stripped-down desktop build of General Bots containing **only Chat and Drive**, distributed as a native installer for a government program. Branch: `release/desktop-chat-drive`, now merged to `main`.

### Design Principles

- **Feature flags, not forks** — all changes use `#[cfg(feature = "desktop-local")]` or runtime config; the default full build is unchanged.
- **Offline-first** — no downloads at first boot; all third-party binaries ship inside the installer.
- **No authentication** — single-user desktop mode via `no_security=true` in `.product.desktop-local`.

### Desktop-Local Contribution Rules

- Commit each completed milestone separately with an English message prefixed `desktop-local:`.
- Do not remove desktop-local features or apps from `main`; condition them with feature flags or runtime configuration.
- Register the license of every third-party binary in `LICENSES-desktop.md` before packaging it.

### Feature Bundle

`botserver/Cargo.toml` defines `desktop-local`:
```toml
desktop-local = [
    "chat", "drive", "security", "directory", "llm", "vectordb",
    "settings", "no-security", "kb-extraction",
    "botcore/desktop-local",
]
```

Build: `cargo build -p botserver --no-default-features --features desktop-local`

### Architecture

```
┌──────────────────────────────────────────────────┐
│  botapp (Tauri 2)                                │
│  ┌─────────────┐   ┌──────────────────────────┐  │
│  │  Sidecar     │──▶│  botserver (desktop-local)│  │
│  │  start/stop  │   │  API :8080               │  │
│  └─────────────┘   │  Services: tables, cache, │  │
│        ▲            │  drive, llm, vector_db    │  │
│        │            └──────────────────────────┘  │
│  ┌─────────────┐                                  │
│  │  WebView     │◀── suite/desktop.html           │
│  │  (hidden     │    /api/product → no_security   │
│  │   until API  │    Auth gate bypassed            │
│  │   responds)  │                                  │
│  └─────────────┘                                  │
└──────────────────────────────────────────────────┘
```

### Sidecar Lifecycle (`botapp/src/desktop/sidecar.rs`)

| Event | Action |
|-------|--------|
| **App startup** | `Sidecar::start(resource_dir)` spawns `botserver.exe` with `BOTSERVER_STACK_PATH` and `BOTSERVER_INSTALLERS_PATH` env vars. Copies `.product.desktop-local` from Tauri resources to stack path. |
| **API poll** | Background async task polls `http://localhost:8080/api/product` every 500ms (120s timeout). Window stays hidden (`visible: false`) until API responds. |
| **API ready** | `window.show()` — WebView loads `suite/desktop.html`. |
| **App exit** | `RunEvent::ExitRequested` → `sidecar.stop()` kills the child process. `Drop` impl as safety net. |

**Binary resolution:** `BOTSERVER_BIN` env var → or same directory as botapp executable.
**Stack path:** `BOTSERVER_STACK_PATH` env var → or `%LOCALAPPDATA%/generalbots/stack` (Windows) / `~/.local/share/generalbots/stack` (Linux).


### Offline Installation (`package_manager/facade/part6.rs`, `part2.rs`)

When `desktop-local` is active:
- `download_and_install()` **refuses network downloads** — components must exist in the `botserver-installers/` cache directory (resolved via `BOTSERVER_INSTALLERS_PATH` or `./botserver-installers/`).
- `data_download_list()` (LLM models) follows the same offline-only policy.
- SHA256 checksums from `3rdparty.toml` are verified after resolving a cached file; mismatch aborts with a clear error.

**Preparing offline installers:**
```bash
# Checksums live in botserver/3rdparty.toml (sha256 per component).
# Put the archives in the cache directory the provisioner reads:
#   ./botserver-installers/  (relative to the working directory)
# or set BOTSERVER_INSTALLERS_PATH to point elsewhere.
```

### Product Configuration

**File:** `botserver/.product.desktop-local` (loaded first when `desktop-local` feature is active, before `.product`).

| Key | Value | Effect |
|-----|-------|--------|
| `apps` | `chat,drive` | Only Chat and Drive in the launcher |
| `suite_default_app` | `chat` | Chat opens automatically on load |
| `sidebar` | `false` | No multi-bot sidebar |
| `no_security` | `true` | UI skips auth gate entirely |
| `search_enabled` | `false` | No omnibox |
| `menu_launcher_enabled` | `true` | Launcher for switching Chat ↔ Drive |

**`suite_default_app`** is a general-purpose feature: any `.product` file can set it. The Suite UI (`desktop.html`) reads it from `/api/product` and resolves it against `APPS_REGISTRY`.

**`no_security`** is parsed in `ProductConfig` (`product/part1.rs`) and exposed in the `/api/product` JSON response (`product/part2.rs`). When `true`, `desktop.html` sets `window.__BOT_IS_PUBLIC__ = true` and removes the `gb-auth-gate` CSS class before the auth check runs.

### Tauri Configuration

| File | Purpose |
|------|---------|
| `botapp/tauri.conf.json` | Base config: `frontendDist: ../botui/ui`, `url: suite/desktop.html`, icons, `bundle.macOS.minimumSystemVersion: 11.0`. No `externalBin` (would fail in dev without binary). |
| `botapp/tauri.desktop-local.conf.json` | Production override: NSIS/MSI/deb/rpm/AppImage/dmg/app targets, `externalBin: ["binaries/botserver"]`, resources mapping for `.product.desktop-local` and `installers/`. Merged via `--config` flag at build time. |
| `botapp/tauri.macos.conf.json` | macOS override: narrows `bundle.targets` to `["dmg", "app"]`, adds `icons/icon.icns` and macOS 11+ metadata. Passed after the desktop-local override so macOS arrays win. |

**NSIS:** Portuguese BR + English, language selector, per-machine install.
**WiX/MSI:** pt-BR + en-US.
**deb:** depends on `libssl3 | libssl3t64`, `libwebkit2gtk-4.1-0`, `libpq5`
and `libgtk-3-0 | libgtk-3-0t64`.
**rpm:** depends on `openssl-libs`, `webkit2gtk4.1`, `libpq`.
Both are built by CI (`--bundles deb,rpm,appimage`); `cargo tauri build` locally
produces the same set under `botapp/target/release/bundle/`.

**Updater:** neither config registers `tauri-plugin-updater` and there is no
`plugins.updater` block. Upgrades are replace-file (AppImage: swap the
executable; deb/rpm: package manager; tarball: re-run `install.sh`); user data
stays in `~/.local/share/generalbots`. The rationale and the steps to wire the
updater later are in `botapp/README.md#installing-and-upgrading`.

### Build Pipeline (CI — `.github/workflows/release.yml`, version tags)

The workflow is the build; the Linux job runs on `ubuntu-22.04` and does:

1. `cargo build -p botserver --release --no-default-features --features desktop-local`
2. `cargo build -p botui --release`
3. `cargo build -p botapp --release --features desktop-local,custom-protocol`
4. Fetch the vendored drive binaries (`drive-bin-v2` release) and the BotModels
   pythonbox into `dist/installers/`
5. `desktop/linux/package.sh <tag> target/release dist dist/installers` → tarball
6. `scripts/build-self-extractor.py` → one executable `generalbots` with the
   payload appended as `[payload.tar.zst][magic+offset+length+sha256]`
7. `cargo tauri build --bundles deb,rpm,appimage` (from `botapp/`, `externalBin`
   prepared as `binaries/botserver-<triple>`) → `.deb`, `.rpm`, `.AppImage`
8. First-run smoke test: unpack, `./start.sh --provision` on a clean `$HOME`,
   assert every component reaches `ready`, then start the sidecar and check
   `/api/product`, `/suite/desktop.html` and a drive upload

The Windows job mirrors steps 1–6 and adds `cargo tauri build --bundles msi,nsis`.
Both packaging steps are `continue-on-error`: a bundler regression must not hide
the tarball, the single file or the raw binaries from the release, so the
release job warns about a missing package instead of failing.

The separate macOS job (`.github/workflows/desktop-macos.yml`) runs on
`macos-14`, stages the Mach-O sidecar with `desktop/macos/stage-sidecar.sh`,
and runs `cargo tauri build --config tauri.desktop-local.conf.json --config
tauri.macos.conf.json --bundles dmg,app`. It publishes an unsigned arm64
`.dmg`/`.app` to a `-macos` pre-release; signing and notarization are future
work (`desktop/macos/README.md`).

Published Linux assets: `generalbots-linux-x86_64.tar.gz` (stable alias),
`generalbots-<tag>-linux-x86_64.tar.gz`, `generalbots` (self-extracting single
file), `generalbots-linux-x86_64` (app), `botserver-linux-x86_64`, and
`SHA256SUMS-linux`. The `.deb`, `.rpm` and `.AppImage` are best effort and
have never shipped in a release; the Windows side publishes `generalbots.exe`,
`.msi` and
`-setup.exe` (NSIS) plus the raw exes.

**Single-file run is the supported "grab and go" path:** download `generalbots`,
`chmod +x`, run. It unpacks itself under `~/.local/share/generalbots` and opens
the setup wizard; no tarball, no `install.sh`. It is still a glibc binary: it
needs `libwebkit2gtk-4.1-0`, `libpq5` and OpenSSL 3 (`libssl3t64` on
Debian 13/Ubuntu 24.04+, `libssl3` on older releases) on the host.

### Testing the Desktop-Local Edition (Dev Mode)

**Prerequisites:** PostgreSQL `libpq.dll` must be in PATH (`C:\pgsql\pgsql\bin` on this machine).

```bash
# Terminal 1: Start botserver (the Tauri window waits for /api/product)
export PATH="$PATH:/c/pgsql/pgsql/bin"
cargo run -p botserver --no-default-features --features desktop-local

# Terminal 2: Start botapp — `beforeDevCommand` serves ../botui/ui on :3000
cargo tauri dev --features desktop-local

# Or test without Tauri — open in browser:
# http://localhost:3000/suite/desktop.html
```

`cargo tauri dev` replaces the old manual `python -m http.server 3000` step:
Tauri runs `npx serve@14.2.7 ../botui/ui -l 3000 -L --no-port-switching`, so a busy
port 3000 fails loudly instead of silently serving from 3001. The hand-written
ACL files (`botapp/permissions/default.toml`, `botapp/capabilities/default.json`)
stay the source of truth; `cargo tauri dev|build` regenerates `gen/schemas` and
validates them.

**Verify `/api/product`:**
```bash
curl -s http://localhost:8080/api/product | python -m json.tool
# Expected: apps=[chat,drive], no_security=true, suite_default_app=chat
```

### gbgov Edition (branch `gbgov`, Windows desktop)

The government edition builds on desktop-local with the `gblite` feature (botserver and botapp) and `.product.gblite`. Its shell is `botui/ui/suite/assistant/assistant.html` (ordered `"use strict"` IIFE modules in `assistant/modules/NN_*.js` on the shared `A` namespace, `--id-*` tokens, pt-BR + en strings, 450 lines per file). Build, live-check and rig instructions for Windows are in `.claude/CLAUDE.md`.

**Identity: one user, two paths.** HTTP requests resolve the signed-in owner through the auth middleware (`botsecurity-auth/src/auth_api/middleware.rs`). The chat WebSocket resolves its own identity in `botserver/src/core/bot/ws/handler.rs`:
1. a token (cookie `gb-access-token`, then the query field `access_token`, also accepted as `token`) resolved by `anonymous_auth::resolve_token_user`;
2. with no token that resolves, the `user_id` query value, which is the id `/api/auth` gave the page;
3. with neither, a new guest (`guest_<id>@anonymous.local` in `users`).

Each handshake logs which of the three it used (`WS handshake: identity=...`). The shell must open the socket only after `/api/auth` has answered (`A._authReady` in `assistant/modules/99_init.js` gates `A.connectWs`). A socket opened earlier carries empty ids. Before the fix, that plus a token sent under a field name the server did not read made every such start run as one fixed guest (`7a724f50-...`, the id derived from an empty string).

When a turn runs as a guest, every per-user lookup does too: subscription accounts, enabled models and the agent workspace (a second `ag-u<guest>` container gets created). Symptom: "Connect your Claude Code / Codex account" while Settings shows the agent as connected. Check the handshake log line, then `user_sessions.user_id` and `message_history.user_id` against `user_llm_accounts.user_id`.

**Subscription agents (`sub:<provider>[/<model>]`).**
- Accounts live in `user_llm_accounts` (status `linked`, per-user `metadata.enabled_models`).
- The CLI's real sign-in lives in the user's Incus container (`/home/claude/.claude/.credentials.json` for Claude Code; `~/.cache/vibe/tmp/gb-<agent>-login.status` is cleared on container restart).
- Disconnecting Claude Code deletes `/home/claude/.claude` entirely.
- A turn re-checks the VM (`relink_from_vm`, 5 s budget) before it refuses.
- Incus calls have deadlines (`botagent/src/vm/incus_run.rs`). A stuck call is killed with its process tree.
- Other containers in the WSL distro belong to other people: never exec into them.

**Database on the desktop.** PostgreSQL on 127.0.0.1:5432, user `gbuser`, trust auth, database `botserver`. Message text is encrypted (`content_encrypted`); use `role`, `llm_model`, `llm_engine`, `llm_provider` and `created_at` to reconstruct a turn. Refused turns log `Subscription turn refused: … code=…`; every turn logs stage lines (`turn stage: …`) and a stalled turn logs `turn stalled before the model call: stage=…`.

**Engines.** Four engine types with one vocabulary everywhere (`assistant/modules/00_engine_names.js`): Local / Modelos locais / Neste computador; Gratuito / Modelo gratuito; Chave própria / Chaves próprias / Servidor ou chave própria; Assinatura / Assinaturas / Agente por assinatura.
- Free model: `FREE_MODEL` in `botsettings/src/model_config/mod.rs`, chosen by measured time to first token. `pipeline/llm/free_model_fallback.rs` replaces it automatically when the gateway says it no longer exists (guarded against loops). The wizard's `FREE_MODEL_ID` must match it.
- Engine refusals travel as `error_code` + `error_params` on the error frame (`pipeline/llm/refusal.rs`, shell `03g_engine_errors.js`): `agent_not_linked`, `agent_switch_off`, `agent_model_unavailable`, `agent_workspace_failed`, `account_model_off`, `free_model_unavailable`, `agent_limit_reached` (shows the CLI's own message verbatim, never retried), `agent_unsafe_version`.
- A selected `sub:` model implies the Agent switch for that turn (`chat_controls::subscription_implies_agent`); the shell shows the switch on and locked.
- The local engine is started inside the turn when it is down (`pipeline/llm/local_recovery.rs`, step `local_engine_start`); engine starts are serialised (`runtime_ctl` `ENSURE_LOCK`). Turn time limits count time without progress (`pipeline/turn_progress.rs`), not total time.
- In the assistant shell, `turn_hooks/computer_action.rs` (the "Rode/Run …" text shortcut) is skipped: those messages go to the model.

**Permissions in the Virtual Machine (rule: nothing runs without a decision, and everything is shown).**
- One gate: `pipeline/vm_consent/` (`ask(identity, VmAction) -> VmDecision`, `report(...)`). VM exec functions require the ticket only the gate issues (`agent_vm_hook/ticketed.rs`). Grants live in `app_permissions` as `vm:<agent>:<thread>` with a conversation scope; "Permitir tudo" is VM-only and never covers protected paths (agent credentials).
- Card in the waiting answer (`08_consent.js`, `08b_consent_vm.js`, bar `08c_consent_vm_bar.js`, send-confirm `08d_consent_vm_wait.js`), steps in `12d_block_vm.js`. Only the owner may resolve a card (`botconsent/src/enforce/resolve.rs`); a card lives as long as its turn; a new message while a card waits replaces the turn (`runs/bus/admit.rs`). Texts for the model go through `native_tools::tell_model` / `ModelOnly`, never the visible answer.
- CLI bridges over a two-way session in the container (`botagent/src/duplex`, `vm::exec_in_vm_duplex`; sessions are tagged and reaped on close): Codex = `codex app-server` with `approvalPolicy:"untrusted"` (`botagent/src/codex/{bridge,turn_loop,app_server}.rs`, `src/llm/subscription/codex_bridge.rs`, pinned `@openai/codex@0.171.0` + bubblewrap, web search disabled); Claude Code = stream-json with `--permission-prompt-tool stdio`, restricted tools + settings so every tool asks (`botagent/src/claude/bridge/`, `src/llm/subscription/claude_bridge.rs`, pinned 2.1.330). Both run a self-check that the CLI really asks; otherwise turns refuse with `agent_unsafe_version`. Antigravity has no bridge yet.
- WSL stops the distro ~15 s after the last client, wiping tmpfs paths like `/tmp` and `/run` in every container. Keep persistent state under `~/.cache/vibe/` instead of tmpfs.
- Rig: `GB_RIG_FAKE_VM=1` (rig server only) fakes VM execution behind the ticket check.

**Accounts and passwords (desktop).** The wizard's administrator record (`admin-credentials.json` in the stack) is checked first and the directory admin is synced to it; the desktop edition writes no plain-text `~/.gb-setup-credentials`. `POST /api/auth/password` changes it (Settings › Conta). "Esqueci minha senha" works only inside the desktop app: a 127.0.0.1-only listener with a secret file in `<stack>\conf\directory\local-recovery.json` and the Tauri command `local_password_reset`. Never log any part of a token or a query string.

**First-run wizard (`botui/ui/wizard/`, embedded in `generalbots.exe`).** Follows the app's identity and Settings › Modelo pattern; always provisions the free engine; logo is the shared lockup (`identity/brand-mark.svg` + "LITE" tag, `identity/lockup.css`; never name a file with "-log": `botui/.gitignore` ignores `*-log*`). Preview it only hidden and isolated: `GB_TEST_RIG=1`, an empty `BOTSERVER_STACK_PATH`, its own `WEBVIEW2_USER_DATA_FOLDER`; never press install.

**Releases are committed.** Every release that reaches the owner's install (a full swap or a hot swap of `botserver.exe`, `generalbots.exe`, `ui/` or `agent/incus.exe`) is built from committed code: commit the changes by area first (exact `git add -- <paths>`, never `git add -A`; messages describe the change only, no co-author lines; reset `botapp/gen/schemas` if a build rewrote it), push to `origin gbgov`, and only then stage and swap. Installed binaries must match a pushed commit, so the build, the rollback copies (`*.prev`, `undo.ps1`) and the board (`GBGOV/MVP.md` section 0, which names the installed commit) always point to a known version. A fix found while checking a release live is committed and pushed before it is swapped in, even when only one file changed.
