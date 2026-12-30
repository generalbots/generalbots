GOAL: Process all GitHub issues offline first, let GitHub CI do the work, download releases here to test and fix code, and loop until no issues remain open. Work in parallel on offline code without waiting for responses. Before closing an issue, comment with evidence and browser-test it; follow the rules in this file. Keep `botbook/` updated when behavior changes.

**DEFAULT ACTION (when the user says nothing specific, greets you like “hi”, or just starts a fresh workspace):** do not talk, ask for confirmation, or wait for instructions — immediately act. List every open issue, fan out the offline fix lanes, let CI build/deploy, run live real-browser UAT for every open issue, fix every failure, and close each issue only when **all criteria pass with evidence and no gaps remain**. Repeat until zero open issues. Output is shipped verified fixes, not a plan.

**Operating model:** run the [Parallel Issue Loop](#-parallel-issue-loop--mandatory-operating-model) below — never idle while compiling, fan out disjoint issue lanes as allowed by the batch contract, close an issue only with browser/test evidence, and loop until zero open issues.

## Start Here — Contributor Navigation

- **Environment setup (rootless web dev or system-wide):** [Contributor Setup & Repository Map](#contributor-setup--repository-map) · [Runtime-only prerequisite check](#runtime-only-checks)
- **UI, design system and product surfaces:** [Workspace Structure](#workspace-structure) · [BotUI Development Mode](#botui-development-mode) · [DESIGN-SYSTEM.md](DESIGN-SYSTEM.md)
- **Feature selection and targeted tests:** [Task-to-file map](#task-to-file-map) · [workspace-test-matrix.toml](workspace-test-matrix.toml) · [Local UAT stack](#local-uat-stack-required-before-closing-issues) · [Mandatory Browser Testing](#mandatory-browser-testing)
- **Security and secrets:** [Security Directives](#security-directives---mandatory) · [Secrets & IPs](#secrets--ips) · [SECURITY.md](SECURITY.md)
<p align="center"><img src="logo.svg" alt="General Bots" width="200"></p>

## Non-Negotiable Rules

| Rule | Directive |
|------|-----------|
| **Default action** | 🚀 If the user says nothing specific (or just greets you), act immediately without asking or narrating: open → fix → CI deploy → real-browser UAT every open issue → close only when every criterion passes with evidence and zero gaps. Never stop at a plan or partial result |
| **Language** | 🌐 ALWAYS respond in English regardless of the user's language — answer directly and concisely |
| **Design System** | 🎨 `DESIGN-SYSTEM.md` at the repo root is the **mandatory standard for every UI in General Bots** (suite, cloud, login, assistant, splash, desktop). Use the `--id-*` identity tokens, local fonts and the accent-only theming contract. The default theme equals the design system exactly; other themes may vary **only the accent color**. Never introduce ad-hoc colors, fonts, radii or shadows. |
| **Temp files** | Stop saving `.png`/files on repo root — use `~/.cache/vibe/tmp/` (or `~/.cache/vibe/opencode/` for logs/screenshots; create dirs if missing). NEVER create new files on root — **exception:** `DESIGN-SYSTEM.md`, the mandatory UI standard, is committed at the root by explicit decision |
| **Backups** | NEVER create `.bak`/`.old`/backup dirs in the repo — use `~/.cache/vibe/tmp/` only; never commit them |
| **Boteval cost** | ✅ Boteval runs on **CI only** (`ci.yml` → `evaluate` / `boteval-run`). ❌ NEVER run `boteval` / `boteval-run` locally or in dev — every task spends paid model calls. Results live in the CI run report only — do not re-run locally for verification, and do not store e2e run history in the repo. |
| **Secrets** | ❌ NEVER include sensitive data (IPs, tokens, passwords, keys) in AGENTS.md or any documentation. Never hardcode credentials in source — use `generate_random_string()` or env vars. Secret files go in `~/.cache/vibe/tmp/` only |
| **Bot restarts** | `config.csv` is retired: DriveMonitor imports it once per bot (`config-csv-imported-at`) and then ignores it. Change settings in Settings or prompts in `.gbot/PROMPT-*.md` — never rely on editing `config.csv` |
| **Branching** | ❌ NEVER change git branches without explicit user approval |
| **Todos** | 📋 Update the todo list REGULARLY — after every completed step, when starting a new phase, and whenever priorities change. Long stretches without todo updates are forbidden |
| **CDP control** | 🖥️ Browser automation MUST be fragmented: one short script = ONE action, print state, STOP. NEVER generate long all-in-one CDP scripts that batch many steps silently |
| **Browser driver** | 🌐 **Chromium**, driven by **Python over CDP**. Background/parallel UAT lanes MUST use one shared **headless single-process Chromium** per user identity with the flags in [Browser CDP Testing](#browser-cdp-testing); use visible Chromium when the operator asks to watch a lane. ❌ **Playwright, Puppeteer and Selenium are FORBIDDEN** — no dependency, no import, no script, no CI install. One user per process/profile: never share cookies or sessions between users. Scale tabs/headless lanes on the shared process to the host memory budget (no fixed cap; see [Browser CDP Testing](#browser-cdp-testing)), one tab per active issue; recycle finished tabs, and never launch a new browser per agent or per assertion. Never close the shared Chromium process itself. Measured baseline: **461 MB with 1 tab → 554 MB with 5 tabs**; each additional tab in one shared instance costs only ~20–30 MB once Chromium is running; start with 6 lanes on the 3.7 GB host and scale up on larger-RAM machines |
| **Containers** | 🧱 Everything runs on **Incus** (`incus` CLI, `images:ubuntu/24.04`). ❌ NEVER document or script `lxc`/`lxd` as the container layer — LXC is not a supported runtime for us (`raw.lxc` in an `incus config set` is an Incus config key and stays). |
| **License** | The project is **MIT** and the copyright holder is **General Bots**. ❌ NEVER describe our own code as AGPL/GPL. ✅ Third-party AGPL notices (Stalwart, Forgejo, Garage, Skytable) are correct and MUST stay |
| **Diesel schema** | 🗄️ `table!`/`joinable!` live ONLY in the `botschema` crate (#1497). NEVER copy a table into a feature crate — re-export `pub use botschema::<table>;`. Change schema via a migration → `diesel migration run` → `diesel print-schema` → update `botschema` → commit. The adequacy/quality guards and review enforce this; see [Diesel Schema Ownership](#diesel-schema-ownership-1497). |
| **Filenames** | 🏷️ Name code and test files for the behavior they cover — NEVER after an issue/ticket/PR number or batch label (`issue_1234.rs`, `issue3551.rs`, `batch_07.rs`). Issue numbers belong in comments/commits, not filenames, so the code stays tracker-agnostic. `scripts/botcheck/src/bin/check-test-layout.rs` enforces this under `scripts/botcheck/tests/` with **no legacy exemptions** — fix a violation by renaming the file and its `mod` / `#[path]` references, never by adding an allowlist entry. |
| **Plans** | 🗂️ Plans, roadmaps, task lists and status tables are stored as **GitHub issues** — an epic (`type:epic`) with one child issue per phase or workstream, progress tracked in their checklists and comments. ❌ NEVER write a plan as documentation: not in `botbook/`, not in a new `.md` file, not in a README. Documentation describes what the product does today; what we intend to do lives in issues. |
| **i18n** | 🌍 NEVER hardcode a user-facing string in suite HTML/JS (no Portuguese, no English literals added by hand). HTML uses `data-i18n` (plus `data-i18n-placeholder`, `data-i18n-title`, `data-i18n-aria-label`) with a catalog key; JS uses `gbT("key", "English fallback")`. Every new or changed key MUST be added to **all** locale catalogs (`botlib/locales/{en,it,ru,pt-BR,es,fr,de,ja,ko,zh-CN}/*.ftl`, one `.ftl` per feature). ❌ NEVER invent `auto-*` keys (machine-generated, no catalog entry — see #2542) and never reuse a key whose meaning does not match. Writes to a status region also need `role="status" aria-live="polite"`. |

### Ports (quick reference)
8080 = botserver API · 3000 = suite · 4000 = cloud · 5000 = login
- Test suite: http://localhost:3000 | cloud: http://localhost:4000 | login: http://localhost:5000
- Test login here: http://localhost:5000/login
- **Login/Signup exclusivity:** `login.generalbots.org` (port 5000) is the **only** domain serving login/signup. Port 4000 (cloud) does NOT serve them — `/login` or `/signup` on 4000 redirects to 5000.
- Rootless `./restart.sh --user` serves the API on `PORT` (default 3080); deployed stacks run the gateway/realtime role binaries on their configured role ports. See [INFRA.md](INFRA.md).

### Local UAT stack (required before closing issues)

#### Cold-start issue contract

An operator may begin with only a GitHub issue number. `AGENTS.md` and `UAT.md`
are the authoritative instructions for selecting the work, preparing the stack,
running the browser checks and deciding whether the issue can close.

From a zeroed checkout, the operator must:

1. Locate or clone the repository and check out the requested working branch.
2. Read this file and `UAT.md` completely before editing or testing.
3. Run `./DEV-DEPENDENCIES.sh --user` from the repository root when compilation
   or a local stack is required. This provisions the rootless Rust toolchain,
   linker configuration and local web-stack without writing system files.
4. Run `./restart.sh --user`, then `./scripts/local-uat.sh --check` or
   `./scripts/local-uat.sh --cdp` when the issue requires UAT.
5. Use the visible local browser through the Python CDP helper described in
   `UAT.md`, with one short action per script and isolated Alice/Bob fixtures.
6. Save screenshots and other redacted evidence under
   `~/.cache/vibe/opencode/uat<issue>_*` and record exact HTTP status, command
   and error text for every failed or unavailable step.
7. Run the focused tests, `scripts/botcheck` checks and compilation required by
   the issue. A source inspection or a zero-test result is not a PASS.
8. Commit and push the correction, comment with the evidence and close only
   after every acceptance criterion has passed. Keep the issue open with a
   detailed blocker when the stack, browser or a required check is unavailable.

`UAT.md` contains the concrete browser flows, fixture rules, evidence naming,
health checks and progressive UAT contract. Do not invent a second UAT process
when an issue number is supplied; use the issue's own acceptance criteria with
these shared steps. This contract makes the normal UAT environment available
from a fresh checkout, but it does not allow credentials, secrets or machine
specific paths to be copied into the repository.

Use the supported rootless lifecycle instead of launching `target/debug/botserver`
directly: without `BOTSERVER_STACK_PATH` it falls back to an empty/default
directory configuration and login/signup fails with invalid directory credentials.

```bash
# First time / after dependency changes
./DEV-DEPENDENCIES.sh --user
./restart.sh --user

# Local Alice and Bob browser sessions (stack must be running)
./scripts/local-uat.sh --check
./scripts/local-uat.sh --cdp      # keep both browsers open for UAT
./scripts/local-uat.sh --status
./scripts/local-uat.sh --stop
./scripts/local-uat.sh --restart

# Chromium headless single-process CDP endpoint (one process per user; scale tabs to available RAM, no fixed cap)
chromium --headless=new \
  --no-sandbox --single-process --no-zygote --in-process-gpu \
  --disable-gpu-compositing \
  --renderer-process-limit=1 --disable-site-isolation-trials \
  --disable-extensions --disable-sync --disable-background-networking \
  --disable-component-update --disable-default-apps --disable-translate \
  --disk-cache-size=52428800 --media-cache-size=52428800 \
  --js-flags=--max-old-space-size=256 --disable-dev-shm-usage --mute-audio \
  --user-data-dir=<profile> --remote-debugging-port=9222 &
```

- The stack defaults to `${GB_LOCAL_PREFIX:-.local}/web-stack`; set
  `BOTSERVER_STACK_PATH` for a non-default prefix. The local directory listens on
  port `8300`; suite/login are `3000`/`5000` and the rootless API defaults to
  `PORT=3080`.
- `scripts/local-uat.sh` needs Python 3.9+ with `websockets>=15`, and the Rust
  toolchain from `DEV-DEPENDENCIES.sh --user`. It
  provisions isolated Alice and Bob profiles, verifies cookies/identity/Drive after
  reload, and writes owner-only credentials under `~/.cache/vibe/tmp/gb-uat-*/`
  (never commit them or paste them into issues).
- Never forward CDP ports or publish them as previews. See [UAT.md](UAT.md) for
  the full local-session and progressive-UAT contract.
- Check that only one process owns the API port before starting another instance.
  `./restart.sh --user --uat` verifies directory logins only.

### Fresh-stack recovery (required when provisioning is retried)

Use `./restart.sh --user` / `./scripts/local-uat.sh` as the supported startup
path. Do not launch `botserver --noconsole` directly and do not create
`.provisioned` by hand: that bypasses component provisioning and can leave Vault,
PostgreSQL or the directory service in a misleading half-ready state.

When a rootless stack is intentionally provisioned in a non-default prefix,
the installer cache must be the cache directory inside that same stack. Before
retrying, copy only verified artifacts into
`<prefix>/web-stack/botserver-installers` and export `BOTSERVER_INSTALLERS_PATH`
to that directory. Never put installer artifacts, credentials or generated
backups in the repository.

If a retry has already created a partial local database, stop PostgreSQL through
the stack scripts, move its data directory to `~/.cache/vibe/tmp/` with a timestamp (do not
delete it), initialize a fresh database through the startup path, and rerun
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
- 🚨 **ALL bot tests MUST be done via Chromium, driven by Python over the CDP port.** ❌ **Playwright/Puppeteer/Selenium FORBIDDEN** (no dependency, import, script or CI install). Background and parallel UAT lanes MUST share one **headless single-process Chromium** process per user identity using the exact flags in [Browser CDP Testing](#browser-cdp-testing); use visible Chromium on the operator's display when asked to watch. One user per process/profile — never mix cookies or sessions between users. Measured on this host: **461 MB with 1 tab → 554 MB with 5 tabs**; extra tabs in the shared instance cost only ~20–30 MB each. ❌ Do not drive the product's chat/suite through raw application WebSocket scripts — only the browser reflects the real state of chat, suggestions, buttons, network errors; CDP itself is the browser transport.
- 🚨 EVERY web-facing task (login, dashboard, settings, etc.) MUST be browser-tested before marking complete. **A shared Chromium process supports memory-scaled concurrent headless tabs/lanes with no fixed cap** (6-lane baseline on the 3.7 GB host; larger-RAM hosts run more; see [Browser CDP Testing](#browser-cdp-testing)), one tab per active issue; recycle a finished issue's tab immediately; NEVER close the Chromium process itself.
- 🔧 **Use installed Chromium** (`command -v chromium`, or `.local/bin/chromium` in rootless installs). Keep the CDP endpoint on loopback (`127.0.0.1`) and never expose it. Launch one headless single-process Chromium per user with the documented flags, then let each lane open/reuse its own tab via CDP. `scripts/uat_browser_step.py` is the one-short-action helper; see [UAT.md](UAT.md) for the session/evidence flow and [Browser CDP Testing](#browser-cdp-testing) for the flags and tab-pool rules.
- 🧪 **CI-controlled builds/deploys:** CI and the deploy pipeline are the build/deploy authority; do not launch local `cargo` builds for parallel lanes. Run headless UAT against the deployed commit and require `/api/product` to match before asserting behavior.
- ⚠️ `--single-process` is an intentional memory optimization for Chromium UAT and is experimental: a crashed tab can take down all tabs in that instance. Keep the watched visible Chromium in a separate process from background headless lanes, and use the multi-process fallback flags if exact font/pixel fidelity is required.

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
- 🚨 **A bot without `PROMPT-{CHANNEL}.md` in its work-dir `.gbot/` silently answers with the generic fallback prompt** (`load_system_prompt_for_channel` in `botserver/src/core/bot/ws/prompt.rs:26`) — no error is logged, tools simply stop being called (e.g. `classify_media` never fires). Shipped templates must therefore commit their `.gbot` prompts with the tool (`templates.rs` → `config_files`, `persist_config_to_git`, `bot_config::write_config_files`); `git_config` recovers orphaned Drive/archived `.gbot` on boot, and the archive pass refuses to delete a Drive `.gbot` that is not in the repo yet.
- The **runtime** materializes and loads bots through Drive (OtterIO `.gbai` buckets) — see `botserver/src/main_module/drive_monitors/`. For git-owned bots that Drive tree is a materialized copy of the bot's ALM repo (`git_bot_monitor`, every 15 s); a change made straight in Drive is out-of-band and gets archived. Never point code at local filesystem paths.

---

## 🔁 Parallel Issue Loop — Mandatory Operating Model

**Rule:** the loop never stops because something is compiling, and never closes an issue without evidence. One session drives; agents execute; the driver verifies.

### The loop

```
1. Pick the next OPEN issue(s)                          → gh issue list --state open
2. Let CI build/test/deploy; do not start local cargo builds while headless UAT lanes run
3. Fan out disjoint headless issue lanes as memory allows (6-lane baseline on the 3.7 GB host; scale higher on larger-RAM hosts), ONE ISSUE EACH → subagent(background=true), one shared Chromium tab per lane
4. While they run: continue with non-overlapping work    → never poll, never sleep
5. Agent result arrives → driver checks the evidence
6. Evidence good → gh issue close --reason completed
   Evidence bad  → comment the FAIL table, leave OPEN
7. Verify the CI-deployed commit via `/api/product`, then re-run the targeted headless UAT
8. Repeat from 1 until `gh issue list --state open` is empty
```

### Fast UAT hand-off (mandatory)

CI is the build/deploy authority for the parallel lanes. Push the focused correction
to the configured branch and let CI + the deploy pipeline build, guard and deploy; do not block
live lanes on a local Cargo build. Continue offline regression, fixture preparation
and issue evidence in parallel, and run live UAT only after `/api/product` shows the
deployed commit. `UAT.md` is the executable acceptance contract: use its synthetic
fixture IDs, existing user fixtures, **headless single-process Chromium over CDP**,
one short Python CDP action per step, and write the required criterion table plus
evidence under `~/.cache/vibe/opencode/uat<issue>_<case>.*`. One shared Chromium
process per user supports memory-scaled concurrent headless tabs/lanes with **no fixed cap** (6-lane baseline on the 3.7 GB host; scale higher on larger-RAM machines — see [Browser CDP Testing](#browser-cdp-testing)); never launch a
new Chromium process per assertion or per issue — recycle tabs and reuse the running
process. If the deployed stack is not ready, keep the issue open and record the exact
service health/status; do not claim browser PASS from an offline-only check.

### Agent distribution and process/RAM watchdog (mandatory)

Always run a parallel wave when disjoint work exists — never idle the whole loop waiting for one compile, deploy or agent. Choose the wave size and split from **available RAM and production health**, not from a fixed issue list:

- **Read the host budget before every fan-out/refill:** check `free -m` (`MemAvailable`) and count existing Chromium/Python helper processes. Keep the reserve `max(1024 MB, 20% of MemTotal)` for the OS, OpenCode/subagents and tooling. Compute how many agent slots fit above the reserve plus browser baseline (`~461 MB × active user processes + ~25 MB × extra tabs`) and per-agent tool memory; use the smaller of the RAM budget and the workflow cap.
- **Default wave mix (percent of active agents):** **~30% live browser UAT lanes**, **~50% offline fix/code lanes**, **~20% offline audit/evidence lanes** (read-only source/test/closure analysis). Example: a 10-agent wave is 3 live UAT + 5 offline fix + 2 offline audit. Keep live UAT to the smallest share that preserves closure throughput: cap concurrent live UAT lanes at **3** on the 3.7 GB/production-DB host, and reduce first when RAM approaches the reserve or production health/DB pool degrades. If live slots are constrained, shift their share to offline fix/audit lanes; never stop parallelizing disjoint offline work.
- **One issue per agent, disjoint files:** never assign two agents to the same issue or overlapping files. One issue result or return frees one slot; immediately refill it from the next open issue/audit while work remains.
- **Process/RAM watchdog while the wave runs (between driver steps, outside browser scripts):** periodically inspect `free -m`, `ps`/`pgrep -af` for the shared headless Chromium pool, one-shot Python/CDP helpers, screenshot/curl/node/ffmpeg workers, and any timed-out or orphaned lane processes. Recycle each finished issue's tab (`Target.closeTarget` for your own target) and reap exited/idle helper processes and temporary scripts so RAM stays above the reserve. Keep one short-lived Python step per action with a timeout; kill timed-out helpers; never leave polling loops or background watchers.
- **Never disturb other active lanes:** do not close the shared Chromium process, another active lane's tab, or production services. If `MemAvailable` approaches the reserve, live lanes stall, or `/health`/DB pool saturates, immediately tell live agents to stop issuing requests and close their own finished tabs, pause new live fan-out, keep offline lanes working, and refill live UAT slots only after RAM and production health recover. Record the check and action in the driver log/evidence.

### Fan-out contract

| Item | Rule |
|------|------|
| **Issue scope** | Work the next open issue in this repository. **Another colleague works in this same worktree** — never edit or commit files they own; stage explicit paths only |
| **Agents per batch** | Offline code prep has a workflow cap of **60** parallel lanes; live headless UAT/closure scales to the **memory budget with no fixed cap** (6-lane baseline on this 3.7 GB host; larger-RAM hosts run more; one shared headless Chromium process per user, one tab per lane). Driver waves use the RAM-scaled **~30% live UAT / ~50% offline fix / ~20% offline audit** distribution and process/RAM watchdog above. One issue per agent, never two agents on the same issue. `vibe3` is an active parallel bucket; lanes may take issues from either label |
| **Offline batch workflow** | Work the open `vibe2` office issues one by one, 50-60 per offline batch across `vibe2` and `vibe3`: each lane edits code and its offline regression only — no server, no browser, no cargo; the driver commits the batch with explicit paths, pushes to the configured branch per CI, and applies the `committed` label. Live headless UAT lanes verify only the deployed CI commit |
| **Lane I/O** | Lanes read files with the file tools/API (read/grep); set active host work from the memory budget (no fixed 6 cap; baseline 6 headless UAT lanes on the 3.7 GB host, scale up on larger machines until `MemAvailable` approaches the reserve) |
| **UAT browser slots** | Every headless UAT lane keeps **one tab** on the shared Chromium process for its user. Lane count is memory-scaled with no fixed cap (see [Browser CDP Testing](#browser-cdp-testing)); baseline 6 tabs/headless lanes on this 3.7 GB host, more on larger-RAM hosts. Recycle a finished issue's tab immediately; never launch a Chromium per lane/assertion; never navigate or close another lane's tab; never close the user's Chromium process |
| **When a code lane finishes** | The driver commits the paths, pushes per CI, and applies the `committed` label to the issue with the commit sha in the closing comment |
| **Closure gate** | Close an issue only with (a) a passing regression run quoted in the comment and (b) a real-browser UAT verdict from Chromium for every visual/interaction criterion, or an explicitly recorded gap the driver accepts. An offline-only run is not UAT; say so in the comment instead of implying it |
| **Overlap** | Agents must own **disjoint files**. Two agents may never edit the same crate/UI app |
| **Code agents** | Read the issue + comments, fix in the working tree, **no commit / no push** — the driver commits |
| **UAT agents** | Browser-only on their assigned headless Chromium tab: run the flow, screenshot/state dump, report PASS/FAIL; no code changes, no commit/push |
| **Compilation** | ❌ NEVER run `cargo` locally for the parallel lanes — CI (`ci.yml` / deploy pipeline) is the build/deploy authority. Local cargo is only for targeted offline checks when explicitly needed and never while headless UAT is running |
| **Server** | ❌ Agents never restart, rebuild, hotfix or kill production services — only CI/deploy or the driver does |
| **Browser** | **Chromium headless single-process** per user identity using the flags in [Browser CDP Testing](#browser-cdp-testing), driven by Python over CDP. Memory-scaled **tabs/headless lanes with no fixed cap** (baseline 6 on this 3.7 GB host, more on larger-RAM hosts); recycle a finished issue's tab immediately. Keep visible watched Chromium in a separate process. ❌ No Playwright/Puppeteer/Selenium. Never navigate or close a tab another **active** agent owns; close the shared Chromium process only on explicit request |
| **Shared worktree** | A colleague commits to the same shared worktree. ❌ Never `git add -A` or stage a whole directory; stage **explicit file paths** from the lane report only. Check `git log -3` and `git diff --cached --name-only` before each commit, `git pull --rebase --autostash` before each push, never force-push, and never touch files outside your issue (vibe, store, notepad, monitoring, clock, recycle) |
| **Screenshots** | `~/.cache/vibe/opencode/uat<issue>_<case>.png` — never in the repo |
| **Closure** | Only the driver closes an issue, and only when the comment body shows per-criterion evidence (screenshot paths, command output, file:line) |

### UAT agent prompt template

```
Read AGENTS.md. You own issue #<N> "<title>". Run its UAT in the live app:
- Headless Chromium CDP endpoint assigned by the driver (Python, no Playwright); share the single-process Chromium instance for your user, open/reuse your OWN tab, and stay within the host memory-scaled lane budget set by the driver (baseline 6 on this 3.7 GB host; no fixed cap on larger machines). NEVER close the Chromium process or navigate/close another tab.
- Test the CI-deployed production URL (or local stack URL assigned by the driver) using short one-action CDP scripts; check `/api/product` commit when CI-controlled.
- One message/action at a time: send, wait, read the reply, decide the next step.
- Screenshots/state → ~/.cache/vibe/opencode/uat<N>_case<k>.png and raw JSON.
- Never restart/rebuild/hotfix services, never run cargo, never commit or push.
- Finish with ONE issue comment/report: per-criterion table (criterion | observed | PASS/FAIL),
  screenshot/raw paths, broken behaviour. Close ONLY if every criterion passes with evidence.
```

### Code agent prompt template

```
Read AGENTS.md. You own issue #<N> "<title>". Root-cause it offline and fix it.
- Only touch files in <owned area>; another agent owns the rest.
- Do NOT commit or push; leave the changes in the working tree.
- Do NOT run cargo while a build is running (check `ps aux | grep -E "[c]argo|[r]ustc"`).
  Validate Rust with `rustfmt --emit stdout <file> >/dev/null`; JS is covered by the botcheck/browser gates.
- No unwrap/expect/panic, no #[allow], no new files at the repo root, no CDN links, files < 450 lines.
- Name files/modules for behavior, never `issue_<n>.rs` / `issue<n>.rs` / `batch_<n>.rs`; rename + update `mod`/`#[path]` instead of exempting (`check-test-layout` has no allowlist).
- Report: root cause (file:line), changed paths with a short diff, what still needs a running server, validation output.
```

### Driver checklist after every batch

- [ ] Every returned agent result has evidence attached (screenshots, test output, file:line)
- [ ] Issues with evidence closed; issues with gaps commented and still open
- [ ] Build finished → restart the affected services → re-run the targeted UAT → update the comment
- [ ] `cargo test -p <touched crate>` green before commit
- [ ] Commit split by area (sheet, docs, chat, …), stage explicit paths, and push to the agreed remote/branch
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
| `./restart.sh --user` | Repository root; after `DEV-DEPENDENCIES.sh --user`; non-root | Builds the role binaries into the local prefix, provisions `${BOTSERVER_STACK_PATH:-.local/web-stack}` only when `.provisioned` is absent, starts `botgateway` + `botrealtime` (or `botserver` + `botui` when `GB_SERVER_ROLE=all`) and writes logs under the prefix; does not erase data. Optional `--uat` runs the directory-login verification | Check the prefixed `botserver.log`/`botui.log` and the health endpoint printed by the start path (`PORT` defaults to `3080` in user mode) |
| `./restart.sh` | Repository root; system-wide dev stack with `.env`, Vault, PostgreSQL and BotModels dependencies | Kills running `botserver`, `botui`, role binaries, `botmodels`/uvicorn and their child processes, rebuilds, sources `.env`, starts BotModels and the API/UI role set; no data reset | `curl http://localhost:8080/health`, `tail -f botserver.log botui.log` |
| `./reset.sh` | Repository root; interactive destructive developer reset — **do not use for the rootless stack** | **Destructive:** deletes `botserver-stack/`, `botserver/botserver-stack/`, `work/`, `.env`, logs and `botserver`/`botui`/`botmodels` state; kills processes and ports 8080/3000; requires typing `PRUNE`; then rebuilds via `./restart.sh` | Post-reset health output; for rootless work remove only the stack directory under `${GB_LOCAL_PREFIX:-.local}/web-stack` when a clean stack is intended |

Windows entry points have a Windows host scope: `DEV-DEPENDENCIES.cmd` checks Git/Cargo/Rust and adds the `x86_64-pc-windows-gnu` target, MinGW and PostgreSQL `libpq` under `C:\pgsql\pgsql` (sets `PQ_LIB_DIR` and edits `.cargo\config.toml`); `DEPENDENCIES.ps1` installs/verifies Windows build prerequisites; `PROD-DEPENDENCIES.ps1 -Check` is the read-only runtime prerequisite report and `PROD-DEPENDENCIES.ps1 -Install` prints remediation without downloading or installing; `restart.ps1` is the Windows restart entry point (`GB_SERVER_ROLE=all` selects `botserver` + `botui`). The Linux service stack, Incus agent and rootless `DEV-DEPENDENCIES.sh --user` path are Linux-only.

Cargo configuration note: `.cargo/config.toml` is checked in with shared defaults (parallel jobs, line-level debug info, 256 codegen units). `DEV-DEPENDENCIES.sh` may rewrite it; in `--user` mode the machine-local linker/`PKG_CONFIG_PATH` settings live in `$CARGO_HOME/config.toml`, so keep personal linker paths out of the checked-in file.

#### Runtime-only checks

Run `./PROD-DEPENDENCIES.sh --check` when you only need to run published binaries; it never installs anything. On Linux it calls `DEPENDENCIES.sh --check`; on macOS it reports the unsigned desktop-bundle limitations; on Windows use `PROD-DEPENDENCIES.ps1 -Check`. Use `DEV-DEPENDENCIES.sh --user` only when you need to compile the rootless web stack.

#### Task-to-file map

| File or directory | Open it when you need… |
|---|---|
| `README.md` | Product overview, architecture summary, ports, repository layout and build instructions |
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
| `.github/workflows/` | GitHub Actions CI, deploy, release, security and BotBook publishing definitions that run the gates after pushing the working branch or `main` |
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
- **Binaries:** build outputs under `target/debug/`; the server bundle manifest `scripts/server-binaries.txt` lists every delivered executable (`botserver`, `botui`, ten role binaries and `botserver-tools`). `restart.sh --user` starts `botgateway` + `botrealtime` by default.
- **Env file:** `.env` at the repository root (git-ignored) contains only Vault connection values (`VAULT_ADDR`, `VAULT_TOKEN`/`VAULT_TOKEN_FILE`, `VAULT_CACERT`).
- **Stack data:** `${BOTSERVER_STACK_PATH:-.local/web-stack}` for rootless; `/opt/gbo` in containers (`bin/`, `conf/`, `data/`, `logs/`; generated `conf/topology.json`).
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

For a quick check, open BotUI's `/mail`, `/calendar` and `/chat` in Chromium (headless or visible) at 390 × 844 and desktop width. Check that the drawer leaves titles readable, the inbox finishes loading or explains why it cannot, the calendar changes weeks, and typing and Send fit in the viewport. Report signed-out or unavailable services separately from layout results. A browser viewport check does not verify the Android WebView.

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
User message (WebSocket) → botserver/src/core/bot/ws/handler.rs
  1. Handshake / identity → WS handler resolves the signed-in user (cookie/token/guest)
  2. start.bas            → runs once per session from the bot's `.gbot`/`.gbdialog`
  3. Turn pipeline        → botserver/src/core/bot/pipeline/ (consent gate, KB/RAG, catalog, tools, sink)
  4. TOOL_EXEC (type 6)   → executes the tool's compiled `.ast` directly; no LLM, no KB
  5. Streaming delivery   → WebSocket chunks; UI renders chat/suggestions in the desktop shell
```

Protocol message types live in `botlib/src/message_types.rs` (the server-side pipeline is documented under `botbook/src/`). Role binaries and the single-host/distributed split are defined by `botcontracts::roles` and `botbook/src/11-hardware-scaling/multi-machine.md`.

### Message Types

| ID | Name | Purpose | LLM Used? |
|----|------|---------|-----------|
| 0 | EXTERNAL | External message | No |
| 1 | USER | User message | Yes |
| 2 | BOT_RESPONSE | Bot response | No |
| 3 | CONTINUE | Continue processing | No |
| 4 | SUGGESTION | Suggestion type in the protocol | Yes |
| 5 | CONTEXT_CHANGE | Context change | No |
| 6 | **TOOL_EXEC** | **Direct tool execution** | **No — bypasses LLM** |
| 7 | SYSTEM | Reserved; no sender in server/suite | No |
| 8 | SWITCHER_TOGGLE | Switcher state change from the chat UI | No |
| 9 | UI_ACTION | UI action plan (`plan`) executed by the UI orchestrator | No |

**TOOL_EXEC (Type 6):** frontend sends `message_type: 6` → backend executes the tool `.ast` directly via Rhai. NO KB injection, NO LLM call. Result appears immediately in chat. `botlib/src/message_types.rs` is the authority; `botcore::shared::enums::MessageType` is a separate media-type enum and must not be confused with it.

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
**SPECIAL FILE — DO NOT CALL WITH CALL.** Its `BEGIN TABLE … END TABLE` blocks are merged into the bot's `.gbdialog/tables.bas` by `git_bot_monitor` (`botserver/src/main_module/git_bot_monitor/source_ops/tables.rs`); the database layer materializes those table definitions.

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
                                   ' Calls the BotModels detection endpoint (`POST /api/detect`)
```

---

## Drive & Vault Operations — MANDATORY

**Sources of truth:** for git-owned bots (reform #1501/#1505) `.gbdialog/` scripts and `.gbot/` prompts live in the **bot's ALM repository** — edit them there, commit, push; `git_bot_monitor` materializes the repo into Drive within 15 s. Never "fix" those files by writing straight into Drive: the Drive copy is a materialized artifact and the next sync (or archive pass) clobbers or archives it. Drive (OtterIO) remains the home of runtime state — `.gbkb` knowledge, `.gbdrive` user files and media — manipulated with `oc`, never by touching the local filesystem. `config.csv` is retired: the monitor imports it once per bot and ignores it afterwards; write settings in Settings or prompts in `.gbot/PROMPT-*.md`.

### Drive Bucket Hierarchy

The tenant layout is an org bucket containing workspace prefixes, each holding several bots — there is NO per-bot bucket:
```
{org}.gborg/                         # org (tenant) bucket
└── {workspace}.gbai/                # workspace = branch container
    ├── {bot}.gbot/                  # prompts (PROMPT*.md) + retired config.csv
    ├── {bot}.gbdialog/              # BASIC scripts/tools
    ├── {bot}.gbkb/                  # knowledge-base documents
    └── {bot}.gbdrive/               # user files and media
```
- **Discovery:** `botserver/src/main_module/drive_monitors/` scans `.gborg` buckets → lists `.gbai/` prefixes (workspaces) → extracts bot names from object keys `{workspace}.gbai/{bot}.gbdialog/file.bas` → creates `bots` rows (one per bot).
- **Workspace ↔ Drive mismatch:** the SaaS cloud UI (`cloud_workspaces` table) is populated only by signup (`create_cloud_workspace_inner`) or the "New Workspace" API. A `.gborg` uploaded directly via `oc` gets its org + bots auto-created by drive_monitor but has **no `cloud_workspaces` row**. Renaming a workspace row does NOT rename Drive bots.

### Vault / OpenBao credential retrieval (canonical — reuse everywhere)
The bundled secrets engine is OpenBao (`bao` CLI; environment variables and paths keep the `VAULT_*` / `secret/gbo/*` names).
```bash
source <(grep -E '^VAULT_' "${BOTSERVER_STACK_PATH:-.local/web-stack}/.env")   # ONLY Vault connection vars
[ -n "${VAULT_TOKEN_FILE:-}" ] && export VAULT_TOKEN="$(cat "$VAULT_TOKEN_FILE")"
export VAULT_CACERT="${BOTSERVER_STACK_PATH:-.local/web-stack}/conf/system/certificates/ca/ca.crt"
BAO_BIN="${BOTSERVER_STACK_PATH:-.local/web-stack}/bin/vault/bao"
DRIVE_ACCESSKEY=$("$BAO_BIN" kv get -field=accesskey secret/gbo/drive)
DRIVE_SECRET=$("$BAO_BIN" kv get -field=secret secret/gbo/drive)
DRIVE_PORT=$("$BAO_BIN" kv get -field=port secret/gbo/drive)
<oc> alias set local "http://127.0.0.1:${DRIVE_PORT:-9100}" "$DRIVE_ACCESSKEY" "$DRIVE_SECRET" --api s3v4
```
Use only Vault connection variables in `.env` (`VAULT_ADDR`, `VAULT_TOKEN` or `VAULT_TOKEN_FILE`, `VAULT_CACERT`); other endpoints belong to the installer/service units. Never paste tokens or keys into docs, logs or issues.

### Workflow for ANY bot file operation
1. Get credentials from Vault (above) → 2. Configure oc → 3. Pull the file to `~/.cache/vibe/tmp/` for INSPECTION.
   - `.gbkb` / `.gbdrive` content (Drive-owned): edit locally in `~/.cache/vibe/tmp/`, push back with `oc` → drive_monitor reloads.
   - `.gbdialog/` scripts and `.gbot/` prompts of a git-owned bot: make the change in the bot's ALM repo and push — NEVER write script edits back to Drive.

### Common oc operations
```bash
<oc> ls local/                                                       # List org buckets
<oc> ls local/{org}.gborg/{workspace}.gbai/                          # List workspace entries
<oc> cp local/{org}.gborg/{workspace}.gbai/{bot}.gbdialog/start.bas ~/.cache/vibe/tmp/  # Inspect dialog (read-only for git-owned bots)
<oc> ls local/{org}.gborg/{workspace}.gbai/{bot}.gbkb/docs/          # List KB documents
<oc> cp ~/.cache/vibe/tmp/document.pdf local/{org}.gborg/{workspace}.gbai/{bot}.gbkb/docs/  # Upload KB doc (Drive-owned)
<oc> ls local/{org}.gborg/{workspace}.gbai/{bot}.gbdrive/            # Inspect user files/media (Drive-owned)
```
Use the `oc` client installed with the bundle (inside the drive container or `PATH=/opt/gbo/bin:$PATH`). Never copy `work/` or local materialized trees back into Drive.

### LLM Configuration
- **Per-bot Vault path:** `secret/gbo/{org}/{branch}/{bot}` (e.g. `llm-url`, `llm-model`, `llm-key`); **global fallback:** `secret/gbo/llm`.
- **Operator surface:** Settings → Model owns the per-bot selection (`bot_configuration`); provider credentials are written by the Integrations UI/Vault. System prompts live in `.gbot/PROMPT.md` / `PROMPT-{CHANNEL}.md`, not in `config.csv` or Vault.
- **How it works:** provider selection is resolved at boot from Vault/Settings; changes apply after the affected service restarts. See `botbook/src/10-configuration-deployment/llm-config.md` and `secrets-management.md`.

---

## Browser CDP Testing

### Start Chromium headless single-process (one user per process, shared tabs)
Chromium is the browser driver: it renders with the real Blink/V8 engine (same as visible Chromium) while one long-lived headless process serves multiple tabs. Use **one Chromium process per user identity** and share its tabs across parallel headless lanes for that user. Measured on this host: **461 MB with 1 tab → 554 MB with 5 tabs**; each extra tab in the shared instance costs only ~20–30 MB once Chromium is running. The shared process supports **memory-scaled concurrent headless tabs/lanes with no fixed cap** — 6 lanes is the verified baseline on the 3.7 GB host, and larger-RAM machines scale higher.

```bash
# Background/parallel UAT lanes — one user per process/profile; scale tabs to the memory budget
chromium --headless=new \
  --no-sandbox --single-process --no-zygote --in-process-gpu \
  --disable-gpu-compositing \
  --renderer-process-limit=1 --disable-site-isolation-trials \
  --disable-extensions --disable-sync --disable-background-networking \
  --disable-component-update --disable-default-apps --disable-translate \
  --disk-cache-size=52428800 --media-cache-size=52428800 \
  --js-flags=--max-old-space-size=256 --disable-dev-shm-usage --mute-audio \
  --user-data-dir=<profile-for-one-user> --remote-debugging-port=<port>
```
Check first: `pgrep -af "chromium.*--headless=new"`

- **One user per process/profile:** each identity gets its own `--user-data-dir` and cookie/session state; never mix two users in one Chromium process. Multiple tabs/agents for the same user share that user's process. A two-user UAT uses two isolated processes (one per user).
- **Memory-scaled parallelism budget (no fixed 6-lane cap):** before fan-out, launch one Chromium process per active user identity, then read available RAM (`free -m` or `/proc/meminfo` `MemAvailable`). Reserve `max(1024 MB, 20% of MemTotal)` for the OS, OpenCode/subagents and tooling. Estimate browser use as `~461 MB × active user processes + ~25 MB × extra tabs` (measured: 461 MB 1 tab → 554 MB 5 tabs; ~20–30 MB per extra tab). Add tabs/lanes one at a time while disjoint issues remain and `MemAvailable` stays above the reserve. On the 3.7 GB host start with **6 concurrent headless lanes** as the verified baseline (not a cap); 8/16/32 GB hosts scale to their computed memory budget. If `MemAvailable` approaches the reserve, recycle finished tabs or shrink the wave; never exceed the memory budget. Pair this with the [Agent distribution and process/RAM watchdog](#agent-distribution-and-processram-watchdog-mandatory): monitor Chromium plus one-shot Python/CDP and helper processes, recycle finished tabs/helpers, and abort/refill live lanes according to RAM and production health.
- **Visible watched lane:** when the operator asks to watch, launch visible Chromium on the operator display with the same flags **without `--headless=new`**; keep it in a separate process from background headless lanes so a background tab crash cannot kill the watched session.
- **Loopback CDP only:** keep `--remote-debugging-address=127.0.0.1` and never expose the endpoint. Chromium exposes `/json/version` and `/json/list`; use the browser `webSocketDebuggerUrl` from `/json/version` (or a page target's `webSocketDebuggerUrl` directly). Each lane opens/reuses its own tab via CDP (`Target.createTarget` → `Target.attachToTarget`).
- 🔐 **Production login origin:** authenticate on `https://login.generalbots.org/` (the only login/signup origin), e.g. `fetch('/api/auth/login', {method:'POST', credentials:'same-origin', ...})` from that page. The session cookie is scoped to `.generalbots.org`; then navigate to the target workspace product subdomain (e.g. `https://{workspace}.generalbots.org/slides`) and verify `/api/auth/me`. Logging in directly on a product subdomain is not the supported flow.
- **Reuse rule:** never launch a new Chromium per step, per assertion or per issue. Keep only as many tabs/headless lanes as the memory budget allows (one tab per active issue; 6-lane baseline on this 3.7 GB host, no fixed cap on larger machines), recycle a finished issue's tab immediately, and **never close the user's Chromium process** during the session.
- ⚠️ **Single-process caveat:** `--single-process` is an experimental memory optimization; a crashed tab can take down all tabs in that instance. If a lane needs exact local-font/pixel fidelity or maximum stability, use the multi-process fallback (same flags minus `--single-process`, keeping `--no-zygote --in-process-gpu --renderer-process-limit=1 --disable-site-isolation-trials`) or visible Chromium; measured ~977 MB for 4 tabs.
- Verified on this host with production `/slides`: Chromium DOM, Web Worker and WASM all work in the headless single-process pool.

### Workflow
1. **One tab per active headless lane/issue** — keep open only as many tabs as the memory budget allows (no fixed cap: 6-lane baseline on the 3.7 GB host, more on larger-RAM hosts; see the memory-scaled parallelism budget above). Reuse/recycle a finished issue's tab immediately. Open via the browser WebSocket flow (`Target.createTarget` → `Target.attachToTarget`) or the launcher helper; never share a tab between active agents.
2. Navigate: `http://localhost:3000/{bot}` (bot chat) or `http://localhost:4000/cloud` (SaaS cloud), or the assigned production direct URL.
3. Interact: type messages, click suggestion buttons, execute tools.
4. 🚨 **NEVER close the Chromium process itself** — it must stay running for the session. Individual tabs belonging to finished issues may be closed/recycled; keep the active batch's tabs as trace evidence until their issue is closed.
5. Evidence at `~/.cache/vibe/opencode/uat<issue>_<case>.png` plus JSON/state dumps under the run directory (never repo root).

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
- Scripts live in `~/.cache/vibe/tmp/` named `{topic}_step{N}_{action}.py`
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

**Bot context comes from the HOST, not a query param:** test a bot on its own platform subdomain — `https://{bot}.<platform>/drive`. On another bot's host (`https://{other}.<platform>/drive?bot={bot}`) the shell derives `window.__INITIAL_BOT_NAME__` from the Host header and the `?bot=` param is ignored — Drive then probes the wrong buckets and never renders.

**Why:** Drive app has 5 top-level tabs (Bots, My Files, Shared, Public, Root). Direct URL skips the `01_state.js` → `99_init.js` chain — no tab bar, no API calls, broken shell.

**Verification:** after login/SSO hop to `/drive`, the desktop shell must be visible (window manager, taskbar, app icons, title bar). Drive appears as a **window inside the desktop**, NOT a standalone full-page view.

**Test in Chromium:** open `http://localhost:3000/`, log in (or SSO redirect), type `/drive` in the desktop launcher; or open a tab over CDP (Python, no Playwright) on the shared headless Chromium process, keeping tabs within the memory-scaled lane budget (one per active headless lane; 6-lane baseline here, no fixed cap).

### Three Pillars of Bot Testing
- **Drive (oc)** — bot runtime files come from OtterIO, manipulated via `oc` with Vault credentials; git-owned `.gbdialog`/`.gbot` sources stay in the bot's repository
- **Vault/OpenBao (`VAULT_*`)** — credentials ALWAYS from the secrets engine; only Vault connection variables may be in `.env`
- **Browser CDP** — browser debugging via Chromium (headless single-process pool per user; visible separate when watched) driven by Python over CDP (never Playwright) — memory-scaled tabs/headless lanes with no fixed cap (6-lane baseline on 3.7 GB; more on larger machines), one per active issue; recycle finished issues' tabs and reuse the running process without closing it. Never drive the product through raw application WebSocket scripts

---

## LLM Navigation Guide

Bots live in Drive; for git-owned bots `.gbdialog/` and `.gbot/` sources live in the bot's ALM repository. Start with:

1. [README.md](README.md) — product overview, ports, repository layout and build instructions.
2. [botbook/AGENTS.md](botbook/AGENTS.md) and `botbook/src/` — architecture, product behavior and maintenance rules.
3. [DESIGN-SYSTEM.md](DESIGN-SYSTEM.md) — mandatory UI contract.
4. [INFRA.md](INFRA.md) — Incus/container operations and deployment.
5. [UAT.md](UAT.md) — local Alice/Bob sessions, browser UAT and evidence rules.
6. [Security Directives](#security-directives---mandatory) and [Mandatory Code Patterns](#mandatory-code-patterns).

---

## Reset Process Notes

- `./reset.sh` is the interactive system-wide reset; it asks for `PRUNE`, stops dev services and rebuilds via `./restart.sh`. Never use it for a rootless stack.
- Rootless stack: `./DEV-DEPENDENCIES.sh --user` then `./restart.sh --user`; data lives in `${GB_LOCAL_PREFIX:-.local}/web-stack`. For a fresh stack, stop the stack and move only that stack directory to `~/.cache/vibe/tmp/` with a timestamp before re-provisioning.
- If startup hangs, check `botserver.log` / `botui.log` under the prefix (or `~/.cache/vibe/opencode/build.log` for builds); Zitadel may need more than 60 seconds on first boot. Check `./scripts/local-uat.sh --status` for local browser sessions.
- Verify services with `curl` against the rootless/role ports in use (`PORT` defaults to 3080 in user mode, 8080 in system-wide dev) and keep browser UAT evidence in `~/.cache/vibe/opencode/`.

---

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
use botlib::security::command_guard::SafeCommand;
SafeCommand::new("allowed_command")?.arg("safe_arg")?.execute()
```

### 3. Error Responses — USE ErrorSanitizer
```rust
// ❌ Json(json!({ "error": e.to_string() }))
// ✅
use botsecurity_core::error_sanitizer::log_and_sanitize;
let sanitized = log_and_sanitize(&e, "context", None);
(StatusCode::INTERNAL_SERVER_ERROR, sanitized)
```

### 4. SQL — USE sql_guard
```rust
// ❌ format!("SELECT * FROM {}", user_table)
// ✅
use botsecurity_core::sql_guard::{sanitize_identifier, validate_table_name};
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
- The workspace tracks one `Cargo.lock` at the repository root; library crates must not add a separate lock file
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

**Enforcement:** `table!` outside `botschema` is caught by the adequacy/quality guards and review; if you find one, move it and re-export.

## Absolute Prohibitions

- NEVER search compiled artifacts under `/target` instead of source
- ❌ NEVER build in release mode for local development / server work — use debug builds. The **only** exception is the desktop packaging pipeline (`.github/workflows/release.yml`, version tags), which builds `--release` for the installers.
- ❌ NEVER run `cargo check` synchronously — run long checks in the background with output under `~/.cache/vibe/tmp/` (or `~/.cache/vibe/opencode/`)
- ❌ NEVER compile directly for production / copy binaries manually or SSH into the bot container to deploy — push to the configured deploy branch and let GitHub Actions run the deploy pipeline to build, test and deploy the verified server bundle (`scripts/install-server-bundle.sh`). See [INFRA.md](INFRA.md) for the deployment/rollback contract.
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
| **apps** (node/python) | `app_{branch}_{slug}` | `app_{branch}_{slug}_dev` | `DATABASE_URL` in the VM `vibe-app.service` / proxy unit (via persistent `/etc/gb-vibe/{unit}.env` EnvironmentFile). **Deploys:** the publish flow resolves the URL once (`publish.rs`) and carries it through `DeploymentRequest.database_url` → gateway → `app.service` (`gateway_runtime.rs` injects `Environment=DATABASE_URL=`); the gateway never invents one. |
| **website** | — (static) | — (static) | none |

- Naming: `botserver/crates/botvibe/src/project_db.rs` (`ensure_project_database`, `drop_project_databases`); `_dev` suffix is **reserved** — manually created bots/apps may not end in `-dev` (`BotDatabaseManager::is_reserved_dev_bot_name`).
- Promotion copies **code only**; databases are never touched by promote/rollback.
- The DB dialog (`botui/ui/suite/vibe/dialog-db/`) has a **dev/prod selector** sending `X-Db-Env: dev|production`; `botdatabase` handlers resolve the `_dev` twin database (created on demand) when `dev` is selected.
- Project delete/eviction drops both databases (`WITH (FORCE)`).

---

## File Size Limits — MANDATORY

**NEVER let a single file exceed 450 lines — split proactively at 350 lines.** When growing beyond:
1. Identify logical groups → 2. Create subdirectory module (`handlers/` Rust, `modules/` JS) → 3. Split by responsibility (`types.rs`, `handlers.rs`, `operations.rs`, `utils.rs`, `mod.rs`) → 4. Keep files focused → 5. Update `mod.rs` re-exports.

### JS Frontend Module Pattern (`botui/ui/suite/<app>/`)
```
<app>.html          # Loads modules via <script> tags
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

- Work offline first: read the whole error list, group by file, fix all issues in a file before rebuilding.
- Keep compilation non-blocking: long builds run in the background with logs under `~/.cache/vibe/opencode/`; run one full runtime build at a time and check `ps aux | grep -E "[c]argo|[r]ustc"` before starting.
- Scoped `cargo check`/`cargo test` are allowed; `scripts/verify-rust-syntax.sh [base-ref]` is the quick syntax gate. Stop local services before a large compile to free RAM; restart via the supported script before browser tests.
- Never use Python/Node batch-fix scripts for repo tooling; fix source directly in Rust/JS and keep changes consistent with existing patterns.
- CI (`.github/workflows/ci.yml`, `release.yml`, deploy workflow) remains the authoritative type/build gate.

---

## Automatic Bot Testing Workflow

**When the user says "test bot":**
1. Ask which bot/workspace to test; do not assume a bot name.
2. Start/verify the stack through the supported lifecycle (`./restart.sh --user` + `./scripts/local-uat.sh --check|--cdp`, or the deployed environment). Never launch `target/debug/botserver` directly.
3. Find the bot in Drive (`oc ls local/`), respecting the org/workspace layout; if it is missing, ask the user where to get it — never copy a local `work/` tree.
4. Verify loading in logs (`[drive_monitor]`) and read `/api/product` on deployed/preview builds before asserting behavior.
5. Use Chromium (headless single-process shared pool for parallel lanes, or visible when watched) over CDP (Python, no Playwright), with tabs/headless lanes scaled to the memory budget (6-lane baseline here; no fixed cap) and one per active headless lane; never close the Chromium process; recycle finished tabs and reuse the running process.
6. Send **one** message per browser step, read the reply, then decide the next message. Never batch-send or pre-define all fields.
7. Capture screenshots and copy console/network errors under `~/.cache/vibe/opencode/` (never repo root); never print tokens/passwords.
8. Report per-case evidence: message sent, observed reply/dialog, suggestions/tools, screenshot path, PASS/FAIL. Close an issue only with that evidence.

Key commands:
```bash
curl -s -o /dev/null -w '%{http_code}' "http://localhost:${PORT:-8080}/health"
grep -E "ERROR|WARN|drive_monitor" botserver.log | tail -20
```

### Vibe Testing — reuse the same project
Each Vibe project raises its own Incus VM (`botserver/crates/botvibe/src/vm_incus/`). Reuse an existing project when testing; only create a new one when isolation is genuinely required, and clean up with `incus delete --force <container>`. Check `df -h /` and `incus list` before spawning VMs.

---

## Cloud SaaS Product Architecture

Products live in `botproducts`, not CRM; they share the `org_id`/`bot_id`/`branch_id` scope as separate domains with no FK between them. `botproducts/src/get_bot_context.rs` resolves the scope (`branch_id = Uuid::nil()` for global SaaS admin mode, or the org branch after signup). Feature chain: `saas` (seeding + cloud API/subscriptions) enables `billing` (`botproducts`) and the CRM/domain crates (`botpeople`, `bottickets`, `botxrm`); the default-bot resolver is wired in `botserver/src/main_module/server/server_layers.rs` and per-crate `get_default_bot_fn` modules.

- Seeding (`botproducts/src/seed.rs`, `seed_default_products`) is idempotent and runs at init only when the `sampledata` feature and `GB_ALLOW_SAMPLEDATA` are enabled. See the source for the current SKU catalog; do not duplicate it in docs.
- Product REST is under `/api/products/*`, with HTMX fragments under `/api/ui/products/*`; Store/Plans/Offers/Dashboard pages live under `botui/ui/cloud/` and signup at `botui/ui/login/signup.html` (port 5000).
- **Never create a separate admin products HTML page**; products appear through the existing Store/Plans/Dashboard pages. Products are not CRM entities; seeding remains idempotent per `branch_id`.

---

## Adding New Features Workflow

### Step 1: Plan
Understand the problem, owning crate, data structures and security implications. Check existing patterns and callers before adding a keyword or endpoint.

### Step 2: Implement
1. **Types** in `botlib/src/models/` (when shared across crates) or the owning crate.
2. **Migration** under `botserver/migrations/<version>-<feature>/up.sql`, following the existing numbering. Run `diesel migration run` → `diesel print-schema` and update `botschema` in the same change.
3. **Diesel model** in the owning crate; consume tables from `botschema` and never declare a local `table!`.
4. **Business logic** in the owning crate returning `Result`; propagate errors and log locally where appropriate.
5. **API endpoint** in the owning route module or `botserver/src/main_module/routes/`, registered next to its siblings with route/contract coverage.

**Security checklist:** validate input (`sanitize_identifier`), require auth and RBAC where needed, apply rate limits, return sanitized errors (`log_and_sanitize`), and use no `unwrap()`/`expect()` in production paths.

### Step 3: Add BASIC Keyword (if applicable)
Register the keyword in the owning `botserver/crates/botbasic_*` crate or `botserver/src/basic/keywords/`, following the existing engine registration pattern. Bridge async work carefully and log errors instead of panicking.

### Step 4: Test
Run focused tests from `workspace-test-matrix.toml` (`cargo test -p <crate>`), add integration coverage under `bottest/` or the owning crate, and add an offline regression in `scripts/botcheck` when appropriate. Do not create ad-hoc files in the repository root.

### Step 5: Expose the feature to the LLM (UI + API automation)
Every new/changed feature must be reachable through **one of the two unified surfaces** — there is no other way for chat/WhatsApp to act:

| Surface | Mechanism | Where it is registered |
|---------|-----------|------------------------|
| **UI/web** (desktop app) | `__ui_plan__` plans actions over apps; frontend calls REST endpoints directly | `ui_automation_instructions()` (ui_plan) reads the app registry `all_apps()` (`botserver/src/apps/registry/`) — add/update the `AppDefinition` there with `id`, `title`, `description` and the apps it can drive |
| **Chat/WhatsApp** (WS) | LLM uses BASIC keywords (`SEND MAIL`, `CREATE FILE`, …), `CALL "tool"` scripts, MCP tools via `.mcp.json`; raw REST is not reachable from chat | prompt files `PROMPT.md` / `PROMPT-{CHANNEL}.md` (`load_system_prompt_for_channel` in `botserver/src/core/bot/ws/prompt.rs:26`), `.mcp.json` in the bot's `.gbdialog/`, keyword registration |

Requirements when adding/changing an endpoint or feature:
1. **Register in the command catalog** so the LLM knows the call surface without a giant system prompt — add the endpoint to the compact catalog with method, path, params and returned JSON; never hardcode full schemas in prompts.
2. **UI features** must appear in `ui_automation_instructions()` (web channel only) so `__ui_plan__` can orchestrate them.
3. **Seed demo data** via `botsampledata` so the feature works on a fresh drive.
4. **Structured, summarized responses:** prefer machine-readable JSON over prose so the LLM can render user-facing answers.
5. If a feature is reachable only through an HTTP endpoint and needs to be answerable in chat, register it in the **API command catalog** — do not add a new BASIC keyword unless it is a chat-native primitive.
6. **RBAC-aware exposure:** mark admin-only capabilities (`admin_only: true` on the command, or a row in `rbac_api_permissions` for endpoint prefixes). The catalog filters admin-only entries via `resolve_user_role`, and the executor enforces the same rule server-side. Never rely on prompt text alone for authorization.

### Step 6: Document
Add to the matching chapter under `botbook/src/` if user-facing; update the module README and API docs for developer-facing changes. Follow [botbook/AGENTS.md](botbook/AGENTS.md) and run the current guard:

```bash
cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin botbook-tools -- botbook_guards --check
```

### Step 7: Commit
Stage explicit paths, commit with a focused English message, and push to the agreed remote/branch; CI builds/tests/deploys it. Never use `git add -A` in a shared worktree.

---

## Testing Strategy

- **Unit tests:** per-crate `tests/` or inline `#[cfg(test)]`; run `cargo test -p <crate>`.
- **Server unit tests:** `cargo test -p botserver --bin botserver --lib` for launcher/shared HTTP runtime; `cargo test -p botserver --lib route_contract` for route tests.
- **Integration tests:** `bottest/` — workflows across crates; run `cargo test -p bottest`.
- **Tenant isolation regression suite:** `bottest/tests/integration/tenant_isolation.rs` — MUST stay green; run `cargo test -p bottest --features integration tenant_isolation` before touching any tenant/bucket/org-scoped handler.
- **Offline regression runner:** see `scripts/botcheck/README.md`; `cargo run --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features runner --bin botcheck -- list --json`.
- **Coverage goals:** critical paths 80%+ · ALL error paths tested · all security guards tested.

### WhatsApp Integration Testing
1. Build with the feature: `cargo check -p botserver --features whatsapp`.
2. Provider credentials live in Vault under the bot's path `secret/gbo/{org}/{branch}/{bot}` (`whatsapp-api-key`, `whatsapp-verify-token`, `whatsapp-phone-number-id`, `whatsapp-business-account-id`); use the Integrations app to write them.
3. Expose a public HTTPS webhook URL for channel callbacks and verify stored messages through the product API/logs. Do not run the old localtunnel script or direct-SQL `messages` checks; schema authority is `botschema`.

---

## Debugging Rules

### CRITICAL ERROR HANDLING RULE
**STOP EVERYTHING WHEN ERRORS APPEAR.** When any error appears in logs during startup or operation:
1. **IMMEDIATELY STOP** — don't continue other tasks → 2. **IDENTIFY** the error + context → 3. **FIX** the root cause, not symptoms → 4. **VERIFY** resolution → 5. **ONLY THEN CONTINUE**. Never ignore or work around errors. **NEVER restart servers to "fix" errors — FIX THE ACTUAL PROBLEM.**

### Log Locations
| Component | Log File | What's Logged |
|-----------|----------|---------------|
| **local stack** | `${GB_LOCAL_PREFIX:-.local}/botserver.log` and `botui.log` (production: service logs per [INFRA.md](INFRA.md)) | API/worker output and script execution |
| **drive_monitor** | server logs, `[drive_monitor]` prefix | File sync, config import, compilation |
| **client errors** | server logs / browser console | JavaScript errors, navigation events |

### Bug Fixing Workflow
1. **Reproduce & diagnose:** read the error and trace the data flow backwards (UI → API → DB/cache → role owner); check logs at each layer and the owning crate.
2. **Find the code:** search the owning crate and route registrations; check `mod.rs` structure and related tests.
3. **Fix minimal changes:** correct the wrong variable/validation/race/config and search for identical patterns elsewhere.
4. **Test locally:** run scoped `cargo check`/`cargo test`, then start/restart through the supported lifecycle (`./restart.sh --user` or system-wide `./restart.sh`) and verify the scenario in the browser with evidence.
5. **Commit & deploy:** stage explicit paths, commit in area-sized changes, and push to the configured branch; GitHub CI builds/tests/deploys through the deploy workflow (see [INFRA.md](INFRA.md)). Never copy binaries or restart production by hand.
6. **Document:** update `botbook/` for user-facing behavior, `INFRA.md` for operational changes, and code comments for invariants.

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
Release profile in `Cargo.toml`: `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "unwind"` (required by the Rust CDP client crate). Weekly: `cargo tree --duplicates`, `cargo machete` (remove unused deps), `cargo audit`. Use `default-features = false` and opt-in features.

### Linting & Code Quality
Clippy lint baseline is enforced by `ci.yml` (`cargo clippy --workspace --exclude botapp --message-format=json` + `check-clippy-baseline` against `botserver/clippy-baseline.toml`). Fix warnings; never add `#[allow(clippy::...)]` or suppress diagnostics.

### Technical Debt Watch
Error-handling debt (`unwrap`/`expect` in production), performance debt (excessive `clone()`/`to_string()`), file size debt (>450 lines).

---

## Continuation Prompt (new sessions)

```
Continue in this workspace following AGENTS.md:
1. Read the issue and the owning crate before editing; keep changes minimal.
2. Run one full runtime build at a time in the background with logs under ~/.cache/vibe/opencode/;
   use scoped cargo check/test or scripts/verify-rust-syntax.sh for quick checks.
3. Fix warnings and errors in source; never add #[allow()] or dead-code suppressions.
4. Validate with focused tests and browser UAT evidence where UI-visible.
5. Stage explicit paths, commit by area, and push to the agreed remote/branch (GitHub CI deploys it).
```

**Remember:** offline first · batch by file · write once · verify last · never block on a build · delete dead code · never commit secrets · update `botbook/` when behavior changes.

---

## Deployment and Production Safety

- **CI/CD authority:** GitHub Actions `.github/workflows/ci.yml` runs quality/security/test gates; `.github/workflows/server.yml` builds and smoke-tests the 13-binary server bundle (`scripts/server-binaries.txt`); the deploy workflow runs on the configured deploy branch and deploys the tested bundle to the configured server target through SSH + Incus + `scripts/install-server-bundle.sh` (with backup, rollback and health checks). `.github/workflows/release.yml` builds tagged desktop/server releases.
- **ALM/Forgejo:** `.forgejo/workflows/` runs the supply-chain/security mirrors on the `gbo` host executor; `.forgejo/workflows/README.md` is the source of truth. Do not rely on old `alm-ci` container or manual deploy instructions.
- **Server roles:** `bot` runs `botgateway` (API/HTTP on port 5858 via the `botserver.service` drop-in) and `botrealtime` (suite/cloud/login on 5859 via `botui.service`), with the gateway supervising the eight workers (`botoffice`, `botagents`, `botinference`, `botvibe-control`, `botvibe-host`, `botmail`, `botscheduler`, `botintegrationworker`). `GB_SERVER_ROLE=all` selects the compatibility `botserver` + `botui` pair. See `botbook/src/11-hardware-scaling/multi-machine.md` and [INFRA.md](INFRA.md).
- **Infrastructure:** Incus containers follow `{tenant}-{component}`; component ids, pins and ports live in `botserver/3rdparty.toml` and `botserver/crates/botcorepkg/src/installer_regs/`; `conf/topology.json` is the generated contract for Caddy, DNS and service ports. The default install set is `vault` (OpenBao), `tables` (PostgreSQL 18), `cache` (Valkey), `vector_db` (Qdrant), `drive` (OtterIO), `directory` (Zitadel 4.20 on 8300), `llm`, `dns`, `email` (Stalwart 0.15; 25/465/993/8025), `proxy`, `meet`; desktop editions install the reduced set (`tables`, `cache`, `drive`, `directory`, `llm`, `vector_db`).
- **Safety rules:** never modify iptables or production services/configs without explicit user approval; never commit credentials, private operator hostnames/IPs or unseal keys; keep secret files and backups in `~/.cache/vibe/tmp/`; use Incus only (never `lxc`/`lxd`); `config.csv` is retired; operate through the documented lifecycle and CI. Full operational runbook: [INFRA.md](INFRA.md).

---

## Desktop-Local Edition

A full desktop build of General Bots (Tauri 2 + local stack) distributed as native installers. It is not a stripped-down Chat+Drive fork; that reduced profile is the `gbgov`/`gblite` edition below.

### Design Principles

- **Feature flags, not forks** — desktop behavior uses `#[cfg(feature = "desktop-local")]`, `.product.desktop-local` or runtime config; the default server build stays unchanged.
- **Offline-first** — no downloads at first boot; third-party binaries and the offline installer cache ship with the installer. Authentication is required (`no_security=false`); the first-run wizard creates the administrator.
- **Contribution rules:** commit completed milestones separately with a focused English commit; keep desktop-local features behind flags/config; register every bundled third-party license in `LICENSES-desktop.md` before packaging.

### Feature Bundle

`botserver/Cargo.toml` defines `desktop-local` as `all-apps`, `embed-ui`, `mail`, `botcore/default`, `botcore/desktop-local` and `botdrive/desktop-local`; `.product.desktop-local` owns the always/preview/hidden split.

Build: `cargo build -p botserver --no-default-features --features desktop-local`

Product file: `botserver/.product.desktop-local` (full desktop suite; `apps` lists essentials, preview/hidden lists mirror the app registry, `suite_default_app=chat`, `sidebar=true`, `search_enabled=true`, `no_security=false`, `shell_mode=true`, `edition=os`).

### Sidecar Lifecycle (`botapp/src/desktop/sidecar.rs`)

| Event | Action |
|-------|--------|
| **App startup** | `Sidecar::start(resource_dir)` spawns the bundled `botserver` with `BOTSERVER_STACK_PATH` and `BOTSERVER_INSTALLERS_PATH`, and copies `.product.desktop-local` into the stack. |
| **API poll** | Polls `http://localhost:8080/api/product`; the window stays hidden until the API answers. |
| **API ready** | `window.show()` — the WebView loads `suite/desktop.html`. |
| **App exit** | `RunEvent::ExitRequested` → `sidecar.stop()`; `Drop` is the safety net. |

**Binary resolution:** `BOTSERVER_BIN` env var, otherwise the same directory as the botapp executable.
**Stack path:** `BOTSERVER_STACK_PATH` env var, or `%LOCALAPPDATA%/generalbots/stack` (Windows) / `~/.local/share/generalbots/stack` (Linux).

### Offline Installation

The offline gate lives in `botserver/crates/botcore/src/package_manager/facade/install.rs` and `install_system_packages.rs`. When `desktop-local` is active, network downloads are refused: components must exist in the `botserver-installers/` cache (resolved via `BOTSERVER_INSTALLERS_PATH` or `./botserver-installers/`), and SHA-256 checksums from `botserver/3rdparty.toml` are verified before use. `data_download_list()` (LLM models) follows the same policy. Prepare installers by placing verified archives in that cache directory; never commit them or place them in the repository root.

### Product Configuration

`botserver/.product.desktop-local` is loaded first when the `desktop-local` feature is active. `suite_default_app` is a general feature read from `/api/product` and resolved against `APPS_REGISTRY`; `no_security` is parsed in `botserver/crates/botcore/src/product/load.rs` and exposed in `botserver/crates/botcore/src/product/get_product_name.rs`. Keep this file aligned with the registry and product guard; do not duplicate its lists in docs.

### Tauri Configuration

| File | Purpose |
|------|---------|
| `botapp/tauri.conf.json` | Base config: `frontendDist: ../botui/ui`, `devUrl: http://localhost:3000`, `beforeDevCommand` runs the Rust static server in `scripts/botcheck/static-server` (serving `../botui/ui` on loopback, no Node server), icons, macOS minimum version. No `externalBin`. |
| `botapp/tauri.desktop-local.conf.json` | Production override: NSIS/MSI/deb/rpm/AppImage/dmg/app targets, `externalBin: ["binaries/botserver"]`, resources for `.product.desktop-local` and installers. Merged with `--config`. |
| `botapp/tauri.macos.conf.json` | macOS override: `dmg`/`app` targets, `icons/icon.icns`, macOS 11+ metadata. |
| `botapp/tauri.gblite.conf.json` / `tauri.mobile.conf.json` | gblite and mobile overrides. |

**Bundle metadata:** NSIS is Portuguese BR + English with language selector; WiX/MSI pt-BR + en-US. `deb` depends on `libssl3 | libssl3t64`, `libwebkit2gtk-4.1-0`, `libpq5` and `libgtk-3-0 | libgtk-3-0t64`; `rpm` on `openssl-libs`, `webkit2gtk4.1`, `libpq`.

**Updater:** no `tauri-plugin-updater` is registered. Upgrades replace files (AppImage executable, deb/rpm package manager, tarball reinstall); user data stays in `~/.local/share/generalbots`. See `botapp/README.md` and `desktop/macos/README.md` for current details.

### Build Pipeline (CI — `.github/workflows/release.yml`, version tags)

The workflow builds the release assets; the Linux job runs on `ubuntu-22.04` and:

1. Builds `botserver` with `--release --no-default-features --features desktop-local`, `botui --release`, and `botapp --release --features desktop-local,custom-protocol`.
2. Fetches the vendored drive binaries from the pinned `drive-bin-v4` release and the internal BotModels pythonbox into `dist/installers/`, verifying available checksums.
3. Packages the Linux tarball with `desktop/linux/package.sh`.
4. Builds the single executable `generalbots` with `cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin botbook-tools -- build-self-extractor ...` (payload format `[payload.tar.zst][magic+offset+length+sha256]`).
5. Builds `deb`, `rpm` and `AppImage` with `cargo tauri build --bundles deb,rpm,appimage` (best effort; a missing package warns without hiding the tarball/single-file/raw binaries).
6. Runs a first-run smoke test: unpack, `./start.sh --provision` on a clean `$HOME`, assert components reach `ready`, start the sidecar and check `/api/product`, `/suite/desktop.html` and a drive upload.

The Windows job mirrors these steps and adds `cargo tauri build --bundles msi,nsis`. The separate macOS job (`.github/workflows/desktop-macos.yml`) runs on `macos-14`, stages the Mach-O sidecar with `desktop/macos/stage-sidecar.sh`, builds `--config tauri.desktop-local.conf.json --config tauri.macos.conf.json --bundles dmg,app`, and publishes an unsigned arm64 `.dmg`/`.app` to a `-macos` pre-release; signing/notarization are follow-up work.

Release assets include the Linux tarball (stable alias plus tag-named), the self-extracting `generalbots`, raw server binaries, `SHA256SUMS`, platform installers when the bundler succeeds, and the Windows `generalbots.exe`/`.msi`/NSIS setup. **Single-file `generalbots` is the supported grab-and-go path:** `chmod +x` and run; it unpacks under `~/.local/share/generalbots` and opens the setup wizard. Host prerequisites for that binary are `libwebkit2gtk-4.1-0`, `libpq5` and OpenSSL 3 (`libssl3t64` on Debian 13/Ubuntu 24.04+, `libssl3` on older releases).

### Testing the Desktop-Local Edition (Dev Mode)

**Prerequisites:** host build dependencies; on Windows PostgreSQL `libpq.dll` must be in `PATH` (`C:\pgsql\pgsql\bin`).

```bash
# Terminal 1: start botserver (the Tauri window waits for /api/product)
cargo run -p botserver --no-default-features --features desktop-local

# Terminal 2: start botapp — beforeDevCommand serves ../botui/ui on 127.0.0.1:3000
cargo tauri dev --features desktop-local

# Or test without Tauri in a browser:
# http://localhost:3000/suite/desktop.html
```

`cargo tauri dev` uses the Rust static server in `scripts/botcheck/static-server` (not Node/npx); a busy port 3000 fails loudly. Hand-written ACL files (`botapp/permissions/default.toml`, `botapp/capabilities/default.json`) stay the source of truth; `cargo tauri dev|build` regenerates `gen/schemas` and validates them.

Verify `/api/product`:
```bash
curl -s http://localhost:8080/api/product
# product JSON: full desktop suite, suite_default_app=chat, no_security=false, edition=os
```

### gbgov Edition (branch `gbgov`, Windows desktop)

The government edition builds on desktop-local with the `gblite` feature (botserver and botapp) and `.product.gblite`: Chat + Drive only, agent-vm compiled, authentication required (`no_security=false`). Its shell is `botui/ui/suite/assistant/assistant.html` (ordered `"use strict"` IIFE modules in `assistant/modules/NN_*.js` on the shared `A` namespace, `--id-*` tokens, pt-BR + en strings, <450 lines per file). Build, live-check and rig instructions for Windows are in `.claude/gbgov-common.md` (private operator files such as `GBGOV/` are read-only/out of repo).

**Identity: one user, two paths.** HTTP requests resolve the signed-in owner through the auth middleware (`botsecurity-auth/src/auth_api/middleware.rs`). The chat WebSocket resolves its own identity in `botserver/src/core/bot/ws/handler.rs`: (1) token from cookie `gb-access-token`, then query `access_token`/`token`, resolved by `anonymous_auth::resolve_token_user`; (2) `user_id` query value from `/api/auth`; (3) a new guest. Each handshake logs which path was used (`WS handshake: identity=...`). The shell must open the socket only after `/api/auth` answers (`A._authReady` in `assistant/modules/99_init.js` gates `A.connectWs`); a socket opened earlier carries empty ids. A guest turn creates guest-scoped lookups (subscription accounts, enabled models, agent workspace) — check the handshake log and `user_sessions`/`message_history` against `user_llm_accounts` before debugging "not connected" symptoms.

**Subscription agents (`sub:<provider>[/<model>]`).**
- Accounts live in `user_llm_accounts` (status `linked`, per-user `metadata.enabled_models`).
- The CLI sign-in lives in the user's Incus container (`/home/claude/.claude/.credentials.json` for Claude Code; `~/.cache/vibe/tmp/gb-<agent>-login.status` is cleared on restart).
- Disconnecting Claude Code deletes `/home/claude/.claude`; a turn re-checks the VM (`relink_from_vm`, 5 s budget) before refusing.
- Incus calls have deadlines (`botagent/src/vm/incus_run.rs`); other containers in the WSL distro belong to other people — never exec into them.

**Database on the desktop.** PostgreSQL on `127.0.0.1:5432`, user `gbuser`, trust auth, database `botserver`. Message text is encrypted (`content_encrypted`); use `role`, `llm_model`, `llm_engine`, `llm_provider` and `created_at` to reconstruct a turn. Refused turns log `Subscription turn refused: … code=…`; every turn logs stage lines (`turn stage: …`) and stalled turns log `turn stalled before the model call: stage=…`.

**Engines.** Four engine types share one vocabulary (`assistant/modules/00_engine_names.js`): local, free, own-key and subscription. `FREE_MODEL` lives in `botsettings/src/model_config/mod.rs`; `pipeline/llm/free_model_fallback.rs` replaces it when the gateway retires it (guarded against loops) and the wizard's `FREE_MODEL_ID` must match it. Engine refusals travel as `error_code` + `error_params` (`pipeline/llm/refusal.rs`, shell `03g_engine_errors.js`): `agent_not_linked`, `agent_switch_off`, `agent_model_unavailable`, `agent_workspace_failed`, `account_model_off`, `free_model_unavailable`, `agent_limit_reached`, `agent_unsafe_version`. A selected `sub:` model implies the Agent switch (`chat_controls::subscription_implies_agent`). The local engine is started inside the turn when down (`pipeline/llm/local_recovery.rs`, step `local_engine_start`); engine starts are serialised (`runtime_ctl` `ENSURE_LOCK`) and turn time limits count time without progress (`pipeline/turn_progress.rs`). In the assistant shell, `turn_hooks/computer_action.rs` is skipped.

**Permissions in the Virtual Machine (nothing runs without a decision, and everything is shown).**
- One gate: `pipeline/vm_consent/` (`ask(identity, VmAction) -> VmDecision`, `report(...)`). VM exec functions require the ticket only the gate issues (`agent_vm_hook/ticketed.rs`). Grants live in `app_permissions` as `vm:<agent>:<thread>` with conversation scope; "Permitir tudo" is VM-only and never covers protected paths.
- Consent cards live in the waiting answer (`08_consent.js`, `08b_consent_vm.js`, `08c_consent_vm_bar.js`, `08d_consent_vm_wait.js`; steps in `12d_block_vm.js`). Only the owner resolves a card (`botconsent/src/enforce/resolve.rs`); a card lives as long as its turn and a new message replaces the waiting turn (`runs/bus/admit.rs`). Texts for the model go through `native_tools::tell_model` / `ModelOnly`, never the visible answer.
- CLI bridges run over a two-way session in the container (`botagent/src/duplex`, `vm::exec_in_vm_duplex`; tagged sessions reaped on close): Codex = `codex app-server` with `approvalPolicy:"untrusted"` (`botagent/src/codex/{bridge,turn_loop,app_server}.rs`, `src/llm/subscription/codex_bridge.rs`, pinned `@openai/codex@0.171.0` + bubblewrap, web search disabled); Claude Code = stream-json with `--permission-prompt-tool stdio`, restricted tools + settings so every tool asks (`botagent/src/claude/bridge/`, `src/llm/subscription/claude_bridge.rs`, pinned 2.1.330). Both self-check that the CLI asks; otherwise turns refuse with `agent_unsafe_version`. Antigravity has no bridge yet.
- WSL stops the distro ~15 s after the last client, wiping tmpfs paths such as `/tmp` and `/run`; keep persistent state under `~/.cache/vibe/`.
- Rig: `GB_RIG_FAKE_VM=1` (rig server only) fakes VM execution behind the ticket check.

**Accounts and passwords (desktop).** The wizard's administrator record (`admin-credentials.json` in the stack) is checked first and the directory admin is synced to it; the desktop edition writes no plain-text `~/.gb-setup-credentials`. `POST /api/auth/password` changes it (Settings › Conta). "Esqueci minha senha" works only inside the desktop app: a 127.0.0.1-only listener with a secret file in `<stack>\conf\directory\local-recovery.json` and Tauri command `local_password_reset`. Never log any part of a token or query string.

**First-run wizard (`botui/ui/wizard/`, embedded in `generalbots.exe`).** Follows the app identity and Settings › Modelo pattern; always provisions the free engine; logo is the shared lockup (`identity/brand-mark.svg` + "LITE" tag, `identity/lockup.css`; never name a file with "-log" because `botui/.gitignore` ignores `*-log*`). Preview only hidden and isolated: `GB_TEST_RIG=1`, empty `BOTSERVER_STACK_PATH`, its own `WEBVIEW2_USER_DATA_FOLDER`; never press install.

**Releases are committed.** Every release that reaches the owner's install (full or hot swap of `botserver.exe`, `generalbots.exe`, `ui/` or `agent/incus.exe`) is built from committed code: commit changes by area first (exact `git add -- <paths>`, never `git add -A`; messages describe the change only, no co-author lines; reset `botapp/gen/schemas` if a build rewrote it), push to `origin` (branch `gbgov`), and only then stage and swap. Installed binaries must match a pushed commit; build metadata, rollback copies (`*.prev`, `undo.ps1`) and the operator board (private `GBGOV/MVP.md`, out of repo) must point to that commit. A fix found live is committed and pushed before swapping, even for one file.
