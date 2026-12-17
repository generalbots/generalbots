use super::*;

/// The stable command list rendered into the prompt and used by discovery.
/// This now comes from the single source of truth in `crate::apps::commands`.
pub fn commands_list() -> Vec<&'static AppCommand> {
    crate::apps::commands::all_commands().iter().collect()
}
/// Full REST surface (method, path, one-line summary). Not injected — only
/// searched on demand through `api.find`, so the LLM knows the entire scale
/// without a giant system prompt. Keep entries grouped by domain.
mod endpoints;

/// #2372 — how many usage-ranked commands may join the named shortlist.
///
/// The baseline list stays in place so a fresh install still has a working
/// surface; this only lets real usage add the busiest extra commands on top.
const USAGE_RANKED_COMMANDS: usize = 4;

/// Full REST surface (method, path, one-line summary). Not injected — only
/// searched on demand through `api.find`, so the LLM knows the entire scale
/// without a giant system prompt. Keep entries grouped by domain.
pub fn all_endpoints() -> &'static [ApiEndpoint] {
    endpoints::all()
}
/// Compact system-prompt fragment teaching the `__api_call__` contract and
/// the routing rule, shortened to the current user's role so admin-only
/// commands are never proposed to regular users.
/// Compact system-prompt fragment teaching the `__api_call__` contract and the
/// discovery round-trip. The injected surface is intentionally tiny — instead
/// of dumping every command (there are now 1000+ harvested endpoints), the LLM
/// is taught to DISCOVER the exact command/endpoint with `api.find`, then EXECUTE
/// it with `api.exec` (or a named curated command). This keeps the prompt small
/// while unlocking the full action surface on every channel.
pub fn api_command_instructions(role: &str) -> String {
    let mut lines = Vec::with_capacity(24);
    lines.push("---".to_string());
    lines.push("## API Commands".to_string());
    // #2562 — suppress "or search the web" when the feature is not compiled.
    let intro = if cfg!(feature = "research") || cfg!(feature = "web-search") {
        "You can call backend commands to read or change business data (fiscal, banking, drive files) \
         or search the web. Answer general-knowledge questions (trivia, definitions, opinions) DIRECTLY \
         with no command."
    } else {
        "You can call backend commands to read or change business data (fiscal, banking, drive files). \
         Answer general-knowledge questions (trivia, definitions, opinions) DIRECTLY \
         with no command."
    };
    lines.push(intro.to_string());
    lines.push(format!(
        "Your role: {role}. Only issue commands you are allowed to use."
    ));
    lines.push("To call one, make the FIRST line of your reply exactly a JSON object:".to_string());
    lines.push("{\"__api_call__\": {\"name\": \"<command>\", \"params\": {<named params>}, \"compose\": true}}".to_string());
    lines.push("then add a short user-facing note after it.".to_string());

    // Discovery contract — never list the full surface in the prompt.
    lines.push("Discovery (2-step, prefer this over guessing a command):".to_string());
    // #3104 — the shortlist below is not the whole catalog. Asked "which
    // translation routes exist?", the model answered from those lines and
    // dropped 11 routes and their parameters. `commands.list` is the on-demand
    // enumeration of the same catalog the caller is allowed to use.
    lines.push("  0. `commands.list` with params {family?, query?}: the catalog on demand — up to 40 entries with method, path and parameter names. Use it when you must name a whole surface (e.g. family=translation) instead of searching for one action.".to_string());
    lines.push("  1. `api.find` with params {query}: returns the matching curated command OR a harvested endpoint (kind, name/method/path, summary).".to_string());
    lines.push("  2. Run it: `api.exec` with params {method, path, params} executes any registered endpoint; or use the curated command name when returned.".to_string());
    // Models guessed plausible-looking routes (/api/products) that are not in
    // the router and the turn died with "not a registered route" (#2204).
    lines.push("  NEVER invent a REST path: only paths returned by `api.find` are registered. When a curated command below covers the request, call it directly.".to_string());

    // Only the most common commands are named explicitly to avoid prompt bloat.
    // #2561 — the gblite edition has no billing, banking, tax, vibe, tasks or
    // integrations; listing those commands made the model call them and trigger
    // consent prompts / errors for tools that do not exist.
    let prompt_commands: &[&str] = if cfg!(feature = "gblite") {
        &[
            "apps.find",
            "commands.list",
            "api.find",
            "api.exec",
            "drive.list",
            "drive.search",
            "settings.read",
        ]
    } else {
        &[
            "apps.find",
            "commands.list",
            "api.find",
            "api.exec",
            "mail.send",
            "tasks.autotask.create",
            "tasks.autotask.list",
            "vibe.project.change",
            "integrations.actions.list",
            "service.tax",
            "banking.diagnosis",
            "drive.list",
            "products.items.list",
            "billing.invoice.list",
            "billing.payment.list",
            "billing.quote.list",
        ]
    };
    // #2372 — the busiest curated commands join the fixed shortlist, so the
    // named surface follows what people actually run. Capped, deduplicated and
    // role-filtered: an admin-only command recorded by an admin never reaches a
    // regular user's prompt.
    let mut listed: Vec<&'static str> = prompt_commands.to_vec();
    let mut ranked_added = 0usize;
    // Filter before capping: the stats map also holds raw `METHOD /path` keys
    // from api.exec, and on a busy deployment they outnumber curated commands.
    // A fixed pre-filter window would let those raw keys fill every slot and
    // hide the curated commands entirely, so inspect the full ranking and cap
    // only the entries that survive the filter.
    for (name, _count) in crate::apps::top_commands(usize::MAX) {
        if ranked_added >= USAGE_RANKED_COMMANDS {
            break;
        }
        let Some(command) = command_by_name(&name) else {
            continue;
        };
        if listed.contains(&command.name) || (command.admin_only && role != "admin") {
            continue;
        }
        listed.push(command.name);
        ranked_added += 1;
    }
    lines.push("Common commands you may call directly:".to_string());
    for name in listed {
        let Some(cmd) = command_by_name(name) else {
            continue;
        };
        let params = cmd
            .params
            .iter()
            .map(|(n, d)| format!("{n}: {d}"))
            .collect::<Vec<_>>()
            .join("; ");
        lines.push(format!(
            "- {name}: {summary} (params: {params})",
            summary = cmd.summary
        ));
    }
    let rules = if cfg!(feature = "gblite") {
        "Rules: use compose=true when the answer needs prose from the data. Never mention JSON or \
         commands to the user. Discovery: api.find matches command NAMES and SUMMARIES by keyword, not \
         free-form intent, so search with domain words such as 'drive', 'files', 'settings' \
         rather than the user's own phrasing. When the command is listed above, call it directly by name \
         instead of searching."
    } else {
        "Rules: use compose=true when the answer needs prose from the data. Never mention JSON or \
         commands to the user. Discovery: api.find matches command NAMES and SUMMARIES by keyword, not \
         free-form intent, so search with domain words such as 'task', 'automation', 'drive', 'invoice' \
         rather than the user's own phrasing. When the command is listed above, call it directly by name \
         instead of searching. To automate a separate request (never a human-task reminder, follow-up \
         or transfer), call tasks.autotask.create with the intent; to bind a program to a key result, \
         call goals.authorize_automation."
    };
    lines.push(rules.to_string());
    // #4302 — deadline questions are read-only; follow-ups and transfers are
    // reviewed writes. Keep the distinction in the chat contract so the model
    // never routes a human-task deadline request through AutoTask.
    if !cfg!(feature = "gblite") {
        lines.push(
            "- Task deadlines: status questions are read-only (tasks.deadlines.overdue / \
             tasks.deadlines.due_soon, explicit task_id/project_id/assignee_id/mine; never default \
             missing scope to the branch). Preview follow-up (tasks.deadline.preview) before \
             tasks.deadline.approve / tasks.deadline.pause, and preview transfers \
             (tasks.redistribution.preview) before tasks.redistribution.execute with approval, \
             expected_updated_at and request_id. Never use AutoTask for human reminders/transfers, \
             and report sent/transferred only when the service confirms."
                .to_string(),
        );
    }
    // #3083 — the model answered "I don't have a SEND MAIL tool" and instead
    // ran Mail UI automation that claimed a send. Sending is a command, never a
    // plan that presses Send, and a missing relay is reported field by field.
    lines.push(
        "To send an e-mail, call mail.send with to, subject and body (optional using: a connected \
         account) — never open the Mail app to press Send and never claim a send it did not confirm. \
         If it answers that outbound e-mail is not configured, name the missing settings."
            .to_string(),
    );
    // #3102 — a scan or a photo of a receipt has no text layer, so the layout
    // parser reads it. The verbs take a Drive path rather than a base64
    // payload, which a chat turn cannot produce; they answer with counts and a
    // typed locator, never with generated prose. One compact line: the
    // injected surface has a hard size budget (#2035).
    lines.push(
        "- vision.layout.parse / vision.layout.locate: parse a PDF or an image already in Drive \
         (path, optional max_pages, ocr) and say where a phrase lives (path, query). They answer \
         pages/sections/tables or the typed locator: section, table, page or whole document."
            .to_string(),
    );
    // #3099 — the learning loop is a chat action, not a Settings excursion. One
    // line names the read and the writes, so "show me what you learned from
    // this run" resolves to skills.learned.list instead of a guessed endpoint.
    // The injected surface has a hard size budget (#2035): one line, no params.
    lines.push(
        "- skills.list / skills.learned.list: what this bot knows and what it learned from its own \
         runs (id, version, run id); skills.proposals.create derives one from a finished run, \
         skills.proposals.accept stores it after review (admin), skills.enable / skills.disable \
         toggle one (admin)."
            .to_string(),
    );
    lines.join("\n")
}
/// Shared keyword scorer: how many query tokens appear in the haystack.
pub(super) fn score_tokens(hay: &str, tokens: &[String]) -> i32 {
    tokens.iter().filter(|t| hay.contains(t.as_str())).count() as i32
}
pub(super) fn tokens_of(query: &str) -> Vec<String> {
    query
        .to_lowercase()
        .split_whitespace()
        .map(|t| t.to_string())
        .collect()
}
/// App registry search used by the `apps.find` command (covers all apps).
pub(super) fn find_apps(query: &str) -> Vec<Value> {
    let q = tokens_of(query);
    if q.is_empty() {
        return Vec::new();
    }
    let apps = registry::all_apps();
    let mut scored: Vec<(i32, &registry::AppDefinition)> = apps
        .iter()
        .filter_map(|app| {
            let hay = format!(
                "{} {} {} {}",
                app.title.to_lowercase(),
                app.id.to_lowercase(),
                app.description.to_lowercase(),
                app.keywords.to_lowercase()
            );
            let score = score_tokens(&hay, &q);
            if score > 0 {
                Some((score, app))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    scored
        .into_iter()
        .take(3)
        .map(|(_, app)| {
            json!({
                "id": app.id,
                "title": app.title,
                "description": app.description,
                "url": app.url,
            })
        })
        .collect()
}

#[cfg(test)]
mod prompt_surface_tests {
    use super::api_command_instructions;

    /// #2035 — the injected surface is the discovery contract plus ten named
    /// commands. Adding verbs to the catalogue must not grow the prompt.
    #[test]
    fn prompt_stays_small_regardless_of_command_count() {
        let prompt = api_command_instructions("user");
        assert!(prompt.len() < 6000, "prompt grew to {} bytes", prompt.len());
        assert!(prompt.contains("api.find"));
        assert!(prompt.contains("api.exec"));
        // Verbs that exist only in the catalogue must not be listed by name.
        assert!(!prompt.contains("notes.create"));
        assert!(!prompt.contains("database.rows.insert"));
        assert!(!prompt.contains("sheet.cells.set"));
    }

    /// #3083 — `SEND MAIL` must be reachable from chat. The command was in the
    /// catalogue but not chat-executable, so `api.find` filtered it out and the
    /// model answered "I don't have a SEND MAIL tool" and faked a Mail-app send.
    #[test]
    fn the_send_mail_command_reaches_the_prompt_with_its_arguments() {
        let prompt = api_command_instructions("user");
        assert!(
            prompt.contains("mail.send"),
            "mail.send missing from the prompt"
        );
        assert!(
            prompt.contains("never open the Mail app to press Send"),
            "the prompt must forbid the Mail-app send fallback"
        );
        let cmd = crate::core::bot::api_catalog::command_by_name("mail.send")
            .expect("mail.send in the catalogue");
        assert!(
            !cmd.admin_only,
            "the Mail app sends as the same user, so chat cannot be admin-only"
        );
        for param in ["to", "subject", "body", "using"] {
            assert!(
                cmd.params.iter().any(|(name, _)| *name == param),
                "mail.send is missing the {param} argument"
            );
        }
        assert!(crate::core::bot::api_catalog::chat_executable::is_chat_executable("mail.send"));
    }

    /// #3228 — conversational AutoTask authoring had no door: the model was
    /// only told to call `tasks.autotask.create`, so a request to automate a
    /// key result never reached the authoring pipeline and the consent card
    /// stayed inert. The prompt names the command; its arguments travel with
    /// the `api.find` entry, so the injected surface does not grow (#2035).
    #[cfg(not(feature = "gblite"))]
    #[test]
    fn the_conversational_authoring_door_reaches_the_prompt() {
        assert!(
            api_command_instructions("user").contains("goals.authorize_automation"),
            "the authoring command is missing from the prompt"
        );
    }

    /// #3104 — the prompt shortlist is not the catalog: the model must be told
    /// to enumerate it with `commands.list`, and that command must exist, be
    /// chat-executable and carry the filters.
    #[test]
    fn the_catalog_on_demand_reaches_the_prompt() {
        let prompt = api_command_instructions("user");
        assert!(
            prompt.contains("commands.list"),
            "commands.list missing from the prompt"
        );
        assert!(
            prompt.contains("family=translation"),
            "the prompt must show how to enumerate a family"
        );
        let cmd = crate::core::bot::api_catalog::command_by_name("commands.list")
            .expect("commands.list in the catalogue");
        assert!(!cmd.admin_only, "enumerating the catalogue is a read");
        for param in ["family", "query", "limit"] {
            assert!(
                cmd.params.iter().any(|(name, _)| *name == param),
                "commands.list is missing the {param} filter"
            );
        }
        assert!(
            crate::core::bot::api_catalog::chat_executable::is_chat_executable("commands.list")
        );
    }

    /// #2372 — a curated command the deployment actually runs joins the
    /// shortlist, so "common commands" follows usage instead of a fixed list.
    #[test]
    fn usage_ranked_commands_reach_the_prompt() {
        crate::apps::record_command_usage("settings.read", Some("settings"), Some("Read settings"));
        let prompt = api_command_instructions("user");
        assert!(
            prompt.contains("settings.read"),
            "usage-ranked command missing from the prompt"
        );
    }

    /// #2372 — the ranking never proposes an admin-only command to a user.
    #[cfg(not(feature = "gblite"))]
    #[test]
    fn admin_only_usage_ranked_commands_are_role_filtered() {
        for _ in 0..10 {
            crate::apps::record_command_usage("database.rows.delete", Some("database"), None);
        }
        assert!(!api_command_instructions("user").contains("database.rows.delete"));
        assert!(api_command_instructions("admin").contains("database.rows.delete"));
    }

    /// #2372 — raw `METHOD /path` keys must not crowd curated commands out of
    /// a fixed pre-filter window. They are filtered by `command_by_name`
    /// before the shortlist cap is applied.
    #[test]
    fn raw_endpoint_usage_does_not_hide_curated_commands() {
        for index in 0..80 {
            let key = format!("GET /api/zz.rank.raw.{index}");
            for _ in 0..100 {
                crate::apps::record_command_usage(&key, None, None);
            }
        }
        crate::apps::record_command_usage("chat.resume", Some("chat"), None);
        assert!(
            api_command_instructions("user").contains("chat.resume"),
            "curated command hidden behind raw endpoint keys"
        );
    }
}
