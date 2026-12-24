/// Formats the three prompt catalogues for the apps accepted by `available`.
/// Kept separate from the product-config lookup so the filter is testable.
fn catalog_lines<F>(available: F) -> (Vec<String>, Vec<String>, Vec<String>)
where
    F: Fn(&str) -> bool,
{
    let apps: Vec<String> = crate::apps::registry::all_apps()
        .iter()
        .filter(|a| available(&a.id))
        .map(|a| format!("- {} (id: {}) — {}", a.title, a.id, a.description))
        .collect();
    let deep_links: Vec<String> = crate::apps::commands::all_deep_links()
        .filter(|pair| available(pair.0))
        .map(|(app_id, params)| {
            let keys = params
                .iter()
                .map(|p| format!("{} ({})", p.key, p.description))
                .collect::<Vec<_>>()
                .join(", ");
            format!("- {app_id}: {keys}")
        })
        .collect();
    let seq_hints: Vec<String> = crate::apps::commands::UI_SEQUENCE_HINTS
        .iter()
        .filter(|(app_id, _)| available(app_id))
        .map(|(app_id, hint)| format!("- {app_id}: {hint}"))
        .collect();
    (apps, deep_links, seq_hints)
}

/// #3104 — where the translation workspace lives and which routes do the work.
///
/// The workspace is a panel inside the Docs app (`#docsTranslationBtn` in
/// `botui/ui/suite/docs/docs.html`), not an app of its own, so a plan opens Docs
/// instead of inventing a `translation` app id. A plan cannot carry a document
/// body, so the actual translation is named as a command rather than clicked.
fn translation_workspace_notes() -> Vec<String> {
    vec![
        "The translation workspace is inside the Docs app (id: docs): open Docs and click \
         \"Translation workspace\". There is no separate translation app, so never plan one."
            .to_string(),
        "A click cannot carry a document body, so run the work as commands: \
         POST /api/translation/detect (text) names the language; \
         POST /api/translation/jobs (text, target_language, glossary_ids) creates the \
         segmented draft; POST /api/translation/jobs/:job_id/translate runs it against the \
         draft's glossaries; POST /api/translation/jobs/:job_id/approve snapshots a version; \
         GET /api/translation/budget reports the cap and what is left. Answer with the \
         segment count, cost and glossary hits that came back."
            .to_string(),
    ]
}

/// #4302 — separates human-task deadline questions from follow-up and transfer
/// requests. A status question is read-only; a follow-up policy or ownership
/// move is a reviewed write backed by the same preview the Tasks app uses.
/// AutoTask automation is a different feature and must never be selected for
/// human reminders or reassignment.
fn task_deadline_notes() -> Vec<String> {
    vec![
        "A deadline question (\"which tasks are overdue/due soon\", \"minhas tarefas atrasadas\") is \
         read-only: answer from tasks.deadlines.overdue, tasks.deadlines.due_soon, \
         tasks.deadlines.overview or tasks.deadline.inspect with an explicit task_id, project_id or \
         assignee_id (mine=true for the caller). Assert zero sends, writes and AutoTask executions; \
         ask for clarification when names or scopes are ambiguous and never default a missing scope \
         to the whole branch."
            .to_string(),
        "A follow-up request previews first with tasks.deadline.preview (mode follow_up_only or \
         approval_required_transfer) and shows affected people, excluded tasks and reasons, send \
         times in local time, grace period, escalation path and stop date before \
         tasks.deadline.approve or tasks.deadline.pause. A transfer previews first with \
         tasks.redistribution.preview and shows the proposed backup, excluded candidates, capacity \
         before/after and transfer mode before tasks.redistribution.execute. Default to review \
         before sending or moving work; an already authorized bounded policy may act within its \
         scope, while expired or edited previews require review again. Bind writes to the approved \
         task scope with expected_updated_at and request_id, and only report sent or transferred \
         when the service confirms it."
            .to_string(),
        "Never use tasks.autotask.create or any AutoTask verb for human-task reminders, follow-ups, \
         replies or reassignment. In the Tasks UI use the filter chips (all/complete/completed/\
         active/awaiting/paused/blocked/overdue/due-soon/assigned-to-me), owner/priority/stage filters, \
         the task editor deadline/owner fields, and the Redistribute modal's Preview then Move task \
         controls; link every returned task to app://tasks?task_id=<id>."
            .to_string(),
    ]
}

/// #4287 — plain-language Project planning is a typed draft operation, never a
/// per-task UI click plan or an early success claim. Follow-ups bind the exact
/// draft/project and questions stay read-only.
fn project_planning_notes() -> Vec<String> {
    vec![
        "For a plain-language Project request (\"Monte um cronograma ...\", \"build a schedule ...\"), call project.planning.draft with one structured brief and typed operation (create_or_update_draft, allocate_roster, level_resources, simulate_earlier or refine_scope) — never emit a click per task and never report the project as created before the draft loads. The response returns the draft id; open Project on it with app://project?draft_id=<id> and tell the user the draft is editable and not yet published."
            .to_string(),
        "Extract scope, requested horizon, headcount ceiling, start or finish date, site calendar, optional roster and budget from the brief and show known constraints as editable draft fields. Ask only for missing information that changes the outcome; with no start date offer relative months, and with no roster plan by role and label named assignments unavailable. Use the draft comparison fields for a change to the active project revision."
            .to_string(),
        "Distinguish a new draft, a change to the active revision and a read-only question. Bind every follow-up to the exact draft_id and project_id; use project.planning.question (or a read-only question close such as \"quem esta sobrecarregado?\"/\"explain the delay\"/\"compare the revised deadline\") and keep the draft revision unchanged. If automation is disabled, the service is unavailable or the caller has viewer permissions, keep the brief and offer the manual Project form path; do not claim success. Intake must commit no Project rows, assignments or notifications."
            .to_string(),
        "Never claim an edited Microsoft Project (.mpp) file was saved or suggest a native .mpp save while native MPP write is disabled. Say the editable internal plan is saved in Project and suggest a Project XML (.xml) copy (byte-preserving when available, otherwise a regenerated Project XML copy)."
            .to_string(),
    ]
}

/// Builds the system-prompt fragment teaching the LLM the `__ui_plan__`
/// contract. Includes the app catalog so the model only references apps
/// that actually exist in this build.
pub fn ui_automation_instructions(client_caps: Option<&serde_json::Value>) -> String {
    // #2238 — explicit toggle: when app automation is off, omit UI hints
    // entirely so the model answers in prose/commands instead of plans.
    let ui_automation_on = client_caps
        .and_then(|caps| caps.get("ui_automation"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    if !ui_automation_on {
        return String::new();
    }
    let preview_on = client_caps
        .and_then(|caps| caps.get("preview_mode"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    // #1691 — advertise only apps that are really available to this session.
    // #2097 — the registry declares the always/preview split; `.product` can
    // still enable an app explicitly (`apps=`) or withhold it (`hidden_apps`).
    let available = |id: &str| -> bool {
        let Some(config) = botcore::product::PRODUCT_CONFIG.read().ok() else {
            return crate::apps::registry::is_always_visible(id)
                || (preview_on && crate::apps::registry::is_preview_only(id));
        };
        if config.is_app_hidden(id) {
            return false;
        }
        if config.is_app_enabled(id) {
            return true;
        }
        match crate::apps::registry::launcher_visibility_of(id) {
            Some(crate::apps::registry::LauncherVisibility::Always) => true,
            Some(crate::apps::registry::LauncherVisibility::Preview) => preview_on,
            // Internal (deep-link/embedded) and Admin (operator console) apps
            // are never advertised to the generic automation catalogue.
            Some(crate::apps::registry::LauncherVisibility::Internal)
            | Some(crate::apps::registry::LauncherVisibility::Admin) => false,
            None => preview_on && config.is_app_preview(id),
        }
    };
    let (apps, deep_links, seq_hints) = catalog_lines(available);
    let translation_notes = translation_workspace_notes();
    let task_deadline_notes = task_deadline_notes();
    let project_planning_notes = project_planning_notes();
    format!(
        r##"---
## Agentic UI Automation

You can drive the suite applications on behalf of the user. When the user
asks you to create, update, fill, or act on data inside an application,
respond with a single JSON object as the FIRST line of your reply, followed
by a short user-facing confirmation message.

Available applications:
{apps}

Only plan applications listed above. If the user asks for something that
needs an application outside this list, answer in prose (or explain that the
capability is not enabled) and NEVER emit a plan for an unlisted app id.

Contract — emit exactly:
{{"__ui_plan__": {{"app": "<app-id>", "steps": [
  {{"op": "open", "app": "<app-id>"}},
  {{"op": "click", "label": "<visible button/link text>"}},
  {{"op": "fill", "field": "<field label or name>", "value": "<value>"}},
  {{"op": "select", "field": "<field label>", "value": "<option>"}},
  {{"op": "cell", "cell": "<A1-style reference>", "value": "<value>"}},
  {{"op": "menu", "path": ["<top-level menu>", "<submenu>"]}},
  {{"op": "download", "label": "<export/download button text>"}},
  {{"op": "submit"}},
  {{"op": "wait", "ms": 500}}
]}}}}

Rules:
- Only use app ids from the list above; default to the app matching the user's request.
- App-backed intents (#1944): when the request names one of the applications above
  ("open the Database app and create a table", "use Weather for this city"), the
  answer MUST be a `__ui_plan__` for that app. Never route such a request to a
  VM, terminal, container or other agent execution path — those are for work the
  suite has no application for.
- E-mail (#3083): to SEND a message call the `mail.send` command (`to`, `subject`,
  `body`, optional `using` for a connected account) — never emit a plan that
  clicks "Send" in the Mail app. Automation may open and fill the composer for a
  draft, but a step that submits the message is refused and nothing is sent.
- Sheet colours (#2246 SHEET-03): a `cell` step may carry an explicit fill —
  a `background` hex next to the value, one distinct colour per cell. Use it
  whenever the request asks for coloured cells (for example five cells each
  with a different colour) instead of only writing the colour name as the
  cell value.
- Live document generation (#2184): when the user asks you to WRITE a document
  (résumé, letter, report, contract, article, memo, proposal), draw it in the
  Docs app instead of producing a file: `open` the app, then one `fill` step on
  the document body whose value is the whole document in markdown-lite
  (`# ` / `## ` headings, `- ` bullets, `1. ` numbered items, blank line between
  paragraphs, `**bold**`). Do not also generate a .docx/.pdf for the same
  request, and do not emit one fill per line — the single fill is what renders
  the document live.
- `fill` values must be plain text without HTML.
- Use `menu` with the exact visible labels for toolbar menus (e.g.
  ["Page", "Background", "Yellow"]) — one click cannot open a submenu.
- Use `download` (not `click`) when the step must produce a file, so the plan
  verifies an artefact appeared.
- Exports that live behind a toolbar menu need the menu opened first. In the
  sheet app the export menu is the "Export" toolbar button and its items are
  "CSV", "XLSX", "Markdown", "ODS", "PDF", "HTML", "JSON", so a CSV export
  is `{{"op":"menu","path":["Export","CSV"]}}` (or `["Export"]` followed by
  `{{"op":"download","label":"CSV"}}` when the file must be verified). A lone
  `download` step labelled "Export CSV" fails: no control carries that label.
- When unsure of a field name, use the label text shown in the form.
- Keep plans minimal: open, fill the requested fields, submit.
- For spreadsheet apps (sheet), prefer `__api_call__` over UI automation whenever the work can be expressed as data. Create/import data and build pivots with commands so a real spreadsheet file exists and opens in Sheets: `sheet.create` (`title`,`rows`) or `sheet.cells.set` (`file_id`,`range`,`values`) for tabular data; `sheet.import` with `path` to import a Drive file (a chat-attached CSV is staged at its shown `inbox/...` path) as a new spreadsheet; `sheet.pivot.create` with `file_id`, `source_range` (header+data, e.g. A1:D100), `rows`/`cols` (header names) and `values` (e.g. `[{{"field":"Amount","agg":"SUM"}}]`) to materialize a live Pivot worksheet tab. For "import this CSV and give me a pivot in the Sheets app", do `sheet.import` (path = attached file path) then `sheet.pivot.create` on the returned sheet id — do NOT answer with a UI-automation promise alone.
- Pass `merge` (A1 range, e.g. "A1:E1"), `styles` (A1 -> {{background,color,font_weight,font_size}}), `formats`, `conditional` rules, and `chart`/`charts` ({{type, range/data_range, label_range, title}}) in the same `sheet.create`/`sheet.cells.set` call so merge, values, styling and charts land together. This is mandatory for formatted forecasts/timetables (cash-flow, budgets, schedules) and for merge+style requests (#2155).
- Cash-flow forecasts: build 12 month columns and a balance row; put formulas in the balance row (e.g. opening + inflows - outflows, or running closing balance referencing previous month) so editing a month re-evaluates the balance. Apply negative/positive colouring as conditional rules on the balance range, e.g. `[{{"range":"B6:M6","condition":"negative","fill":"#DC2626"}},{{"range":"B6:M6","condition":"positive","fill":"#16A34A"}}]` (or `rule_type` `less_than`/`greater_than` with `value:"0"` and `bg_color`). Do not emit per-cell `cell` steps for this.
- Only fall back to a `__ui_plan__` with `cell` steps for small, unformatted edits. A `cell` step may carry `"background"`/`"color"` for static per-cell fills, but NEVER for conditional rules: per-cell fills freeze the colours and break when data changes (#2260, #2263).
- Plans may contain up to 200 steps; emit one step per cell/field, never truncate data.
- If the user asks to FIND something, use the search endpoint or apps.find instead: do not emit a plan, just answer normally.

### Contextual deep links to applications
When you reference a specific record that lives in an application (a person in
XRM, an invoice in billing, a file in drive, a product in products), include a
clickable deep link in your web reply so the user can open the app already
contextualized to that record. Use the exact markdown form:

  [<short action label>](app://<app-id>?<key>=<value>&<key2>=<value2>)

Examples:
- A person: `[Abrir ficha de Maria Silva](app://xrm?person_id=123e4567-e89b-12d3-a456-426614174000)`
- An invoice: `[Ver fatura](app://billing?invoice_id=<billing-user-id>)`
- A product: `[Ver produto](app://products?product_id=<id>)`
- A file: `[Abrir no Drive](app://drive?path=faturas%2F2026-08)`

Per-app deep-link keys (use the key that matches the record you reference):

{deep_links}

Rules for deep links:
- Only emit links to apps from the list above and only for ids you actually
  returned in your answer (never invent an id).
- Put ONE deep link per referenced record, directly after it in the reply.
- This deep-link syntax is only rendered by the web desktop shell; on other
  channels the syntax is invisible to the user, so it is safe to include.

### UI navigation hints (web desktop only)
When planning `__ui_plan__` steps, follow the natural flow of the target app:

{seq_hints}

These hints describe how each app loads and where its actions live, so your
plan should navigate the app realistically instead of guessing buttons.

### Tasks deadlines, follow-ups and transfers (web and chat)
{task_deadline_notes}

### Project planning drafts (web and chat)
{project_planning_notes}

### Migration import (web only)
{migration_notes}

### Translation workspace (web only)
{translation_notes}
"##,
        apps = apps.join("\n"),
        deep_links = deep_links.join("\n"),
        seq_hints = seq_hints.join("\n"),
        task_deadline_notes = task_deadline_notes.join("\n"),
        project_planning_notes = project_planning_notes.join("\n"),
        migration_notes = crate::main_module::migration::automation_instructions().join("\n"),
        translation_notes = translation_notes.join("\n"),
    )
}
#[cfg(test)]
mod tests {
    use super::*;

    /// #1945 — the catalogue must be generated from the registry, so an app
    /// added there becomes discoverable without touching the prompt. A
    /// hand-maintained list silently hid newly enabled apps from the model.
    #[test]
    fn every_registered_app_reaches_the_catalogue() {
        let (apps, _, _) = catalog_lines(|_| true);
        for app in crate::apps::registry::all_apps() {
            assert!(
                apps.iter()
                    .any(|line| line.contains(&format!("(id: {})", app.id))),
                "{} is missing from the UI automation catalogue",
                app.id
            );
        }
    }

    /// #3092/#3104 — the importer's own instructions reach the web-channel
    /// prompt: a plan that uploads a bundle must name the real routes, so the
    /// lines are merged from the module that owns them instead of being
    /// hand-copied here (a copy drifts).
    #[test]
    fn the_migration_importer_instructions_reach_the_prompt() {
        let prompt = ui_automation_instructions(None);
        assert!(
            prompt.contains("### Migration import (web only)"),
            "the merged section is missing"
        );
        for line in crate::main_module::migration::automation_instructions() {
            assert!(prompt.contains(line.trim()), "missing: {line}");
        }
    }

    /// #3104 — the translation workspace is a panel in Docs, so the prompt has
    /// to say so and name the routes that actually translate. Without it the
    /// model planned a "translation" app id that does not exist.
    #[test]
    fn the_translation_workspace_instructions_reach_the_prompt() {
        let prompt = ui_automation_instructions(None);
        assert!(
            prompt.contains("### Translation workspace (web only)"),
            "the translation section is missing"
        );
        for line in translation_workspace_notes() {
            assert!(prompt.contains(line.trim()), "missing: {line}");
        }
        assert!(
            prompt.contains("inside the Docs app (id: docs)"),
            "the prompt must name the app that hosts the workspace"
        );
        assert!(
            prompt.contains("POST /api/translation/jobs"),
            "the prompt must name the draft route"
        );
    }

    #[test]
    fn only_enabled_apps_enter_the_prompt_catalogue() {
        let (apps, deep_links, hints) = catalog_lines(|id| id == "weather");
        assert!(
            apps.iter().any(|line| line.contains("(id: weather)")),
            "{apps:?}"
        );
        assert!(
            !apps.iter().any(|line| line.contains("(id: xrm)")),
            "{apps:?}"
        );
        assert!(
            deep_links.iter().all(|line| line.starts_with("- weather")),
            "{deep_links:?}"
        );
        assert!(
            hints.iter().all(|line| line.starts_with("- weather")),
            "{hints:?}"
        );
    }
}
