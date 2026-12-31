//! HTMX/HTML fragments for the additional-bot creation sheet (#4232).
//!
//! The fragment adapter calls the same service as the JSON API; every dynamic
//! value is escaped by context before it reaches the markup.

use super::types::*;
use uuid::Uuid;

pub fn escape_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn allowance_sentence(context: &CreationContext) -> String {
    let allowance = &context.allowance;
    let plan = &context.plan.display_name;
    let workspace = &context.workspace.name;
    match allowance.limit {
        Some(limit) => format!(
            "{plan} plan in {workspace}: {} of {limit} bot{} used, {} pending, {} remaining.",
            allowance.used,
            if limit == 1 { "" } else { "s" },
            allowance.pending,
            allowance.remaining.unwrap_or(0)
        ),
        None => format!(
            "{plan} plan in {workspace}: {} bots used, {} pending, unlimited allowance.",
            allowance.used, allowance.pending
        ),
    }
}

fn comparison_html(comparison: &StandardComparison) -> String {
    format!(
        "<section class=\"bot-create-compare\" aria-labelledby=\"bot-compare-title\">\
         <h3 id=\"bot-compare-title\" data-i18n=\"cloud-bot-limit-reached\">Bot limit reached</h3>\
         <p data-i18n=\"cloud-bot-compare-copy\">Compare {name}: {benefit} for ${price:.2}/{period}.</p>\
         <div class=\"bot-create-actions\">\
           <a class=\"btn btn-primary\" href=\"{compare}\" data-i18n=\"cloud-bot-compare-standard\">Compare {name}</a>\
           <button type=\"button\" data-bot-create-cancel data-i18n=\"cloud-bot-stay-free\">Stay on Free</button>\
         </div>\
         </section>",
        name = escape_html(&comparison.display_name),
        benefit = escape_html(&comparison.benefit),
        price = comparison.price_cents as f64 / 100.0,
        period = escape_html(&comparison.period),
        compare = escape_html(&comparison.compare_url),
    )
}

pub fn render_sheet(context: &CreationContext) -> String {
    let creation_id = context.creation_id;
    let workspace_id = context
        .workspace
        .id
        .map(|id| id.to_string())
        .unwrap_or_default();
    let workspace_name = escape_html(&context.workspace.name);
    let branch_name = escape_html(&context.branch.name);
    let org_name = escape_html(&context.organization.name);
    let seller_name = escape_html(&context.seller.name);
    let allowance = escape_html(&allowance_sentence(context));
    let disabled = if context.capability.can_create && !context.allowance.at_limit {
        ""
    } else {
        " disabled"
    };
    let mut options = String::new();
    for template in &context.templates {
        let selected = if template.id == context.recommended_template {
            " selected"
        } else {
            ""
        };
        options.push_str(&format!(
            "<option value=\"{}\"{}>{}{}</option>",
            escape_html(&template.id),
            selected,
            escape_html(&template.label),
            if template.recommended {
                " (recommended)"
            } else {
                ""
            }
        ));
    }
    let permission_html = if context.capability.can_create {
        String::new()
    } else {
        format!(
            "<p class=\"bot-create-owner\" role=\"alert\" data-i18n=\"cloud-bot-owner-required\">{}</p>",
            escape_html(
                context
                    .capability
                    .owner_action
                    .as_deref()
                    .unwrap_or("Ask a workspace owner to create this bot.")
            )
        )
    };
    let compare_html = context
        .comparison
        .as_ref()
        .map(comparison_html)
        .unwrap_or_default();
    format!(
        "<form class=\"bot-create\" id=\"bot-create-form\" hx-post=\"/cloud/partials/bots/create\" \
           hx-target=\"#bot-sheet\" hx-swap=\"innerHTML\" hx-disabled-elt=\"find button[type=submit]\" hx-sync=\"this:drop\">\
           <h2 data-i18n=\"cloud-bot-create-title\">Create a bot in {workspace}</h2>\
           <p class=\"bot-create-dest\" data-i18n=\"cloud-bot-destination\">Destination: {org} / {branch} · {workspace} · Hosted by {seller}</p>\
           <input type=\"hidden\" name=\"creation_id\" value=\"{creation_id}\">\
           <input type=\"hidden\" name=\"workspace_id\" value=\"{workspace_id}\">\
           <label for=\"new-bot\" data-i18n=\"cloud-bot-name\">Bot name</label>\
           <input id=\"new-bot\" name=\"bot_name\" required autocomplete=\"off\" aria-describedby=\"new-bot-address bot-allowance\" value=\"\" data-bot-create-name>\
           <p id=\"new-bot-address\" class=\"bot-create-address\" data-i18n=\"cloud-bot-address\">Address: your bot name in lowercase with hyphens.</p>\
           <p id=\"bot-allowance\" data-i18n=\"cloud-bot-allowance\">{allowance}</p>\
           <label for=\"bot-template\" data-i18n=\"cloud-bot-template\">Template</label>\
           <select id=\"bot-template\" name=\"template\">{options}</select>\
           {permission_html}{compare_html}\
           <div class=\"bot-create-actions\">\
             <button type=\"submit\"{disabled} data-i18n=\"cloud-create-bot\">Create bot</button>\
             <button type=\"button\" data-bot-create-back data-i18n=\"cloud-bot-back\">Back</button>\
             <button type=\"button\" data-bot-create-cancel data-i18n=\"cloud-bot-cancel\">Cancel</button>\
           </div>\
           <p role=\"status\" aria-live=\"polite\" class=\"bot-create-progress\" data-i18n=\"cloud-bot-creating\"></p>\
         </form>",
        workspace = workspace_name,
        org = org_name,
        branch = branch_name,
        seller = seller_name,
        creation_id = creation_id,
        workspace_id = workspace_id,
        allowance = allowance,
        options = options,
        permission_html = permission_html,
        compare_html = compare_html,
        disabled = disabled,
    )
}

pub fn render_pending(creation: &BotCreation) -> String {
    let id = creation.creation_id;
    let name = escape_html(&creation.bot_name);
    format!(
        "<article class=\"bot-tile bot-tile-pending\" id=\"bot-tile-{id}\" \
           hx-get=\"/cloud/partials/bots/status/{id}\" hx-trigger=\"every 2s\" \
           hx-target=\"#bot-tile-{id}\" hx-swap=\"outerHTML\">\
           <span class=\"bot-mark\" aria-hidden=\"true\">…</span>\
           <strong>{name}</strong>\
           <small role=\"status\" aria-live=\"polite\" data-i18n=\"cloud-bot-pending\">Preparing your bot…</small>\
         </article>"
    )
}

pub fn render_ready(creation: &BotCreation) -> String {
    let id = creation.creation_id;
    let name = escape_html(&creation.bot_name);
    let slug = escape_html(&creation.bot_slug);
    let open = creation
        .open_url
        .as_deref()
        .map(escape_html)
        .unwrap_or_else(|| format!("/chat/{slug}"));
    format!(
        "<article class=\"bot-tile bot-tile-ready\" id=\"bot-tile-{id}\" data-bot-tile-id=\"{id}\">\
           <a class=\"bot-tile-link\" id=\"open-bot-{id}\" href=\"{open}\" data-autofocus \
              data-bot-open-id=\"{id}\" aria-label=\"Open {name}\">\
             <span class=\"bot-mark\" aria-hidden=\"true\">{initial}</span>\
             <strong>{name}</strong>\
             <small data-i18n=\"cloud-bot-ready\">Ready</small>\
           </a>\
           <a class=\"bot-open-action\" href=\"{open}\" data-i18n=\"cloud-bot-open\">Open {name}</a>\
         </article>",
        initial = escape_html(&initial(&creation.bot_name)),
    )
}

pub fn render_failed(creation: &BotCreation) -> String {
    let id = creation.creation_id;
    let name = escape_html(&creation.bot_name);
    let workspace_id = creation
        .workspace_id
        .map(|value| value.to_string())
        .unwrap_or_default();
    let template = escape_html(creation.template.as_deref().unwrap_or(""));
    let error_code = escape_html(creation.error_code.as_deref().unwrap_or("failed"));
    format!(
        "<article class=\"bot-tile bot-tile-failed\" id=\"bot-tile-{id}\" data-bot-failed=\"{error_code}\">\
           <span class=\"bot-mark\" aria-hidden=\"true\">!</span>\
           <strong>{name}</strong>\
           <small role=\"status\" aria-live=\"polite\" data-i18n=\"cloud-bot-failed\">Could not finish preparing this bot.</small>\
           <form hx-post=\"/cloud/partials/bots/create\" hx-target=\"#bot-sheet\" hx-swap=\"innerHTML\" hx-sync=\"this:drop\">\
             <input type=\"hidden\" name=\"creation_id\" value=\"{id}\">\
             <input type=\"hidden\" name=\"bot_name\" value=\"{name}\">\
             <input type=\"hidden\" name=\"template\" value=\"{template}\">\
             <input type=\"hidden\" name=\"workspace_id\" value=\"{workspace_id}\">\
             <input type=\"hidden\" name=\"retry\" value=\"1\">\
             <button type=\"submit\" data-i18n=\"cloud-bot-retry\">Retry</button>\
           </form>\
         </article>"
    )
}

pub fn render_status(creation: &BotCreation) -> String {
    match creation.status.as_str() {
        STATUS_READY => render_ready(creation),
        STATUS_FAILED => render_failed(creation),
        _ => render_pending(creation),
    }
}

#[derive(Debug, Clone, Default)]
pub struct DraftFields {
    pub creation_id: Option<Uuid>,
    pub bot_name: String,
    pub template: String,
    pub workspace_id: Option<Uuid>,
}

fn draft_inputs(draft: &DraftFields, include_name: bool) -> String {
    let creation_id = draft
        .creation_id
        .map(|value| value.to_string())
        .unwrap_or_default();
    let workspace_id = draft
        .workspace_id
        .map(|value| value.to_string())
        .unwrap_or_default();
    let name_input = if include_name {
        format!(
            "<input type=\"hidden\" name=\"bot_name\" value=\"{}\">",
            escape_html(&draft.bot_name)
        )
    } else {
        String::new()
    };
    format!(
        "<input type=\"hidden\" name=\"creation_id\" value=\"{}\">\
         <input type=\"hidden\" name=\"workspace_id\" value=\"{}\">{}{}",
        escape_html(&creation_id),
        escape_html(&workspace_id),
        name_input,
        if include_name {
            format!(
                "<input type=\"hidden\" name=\"template\" value=\"{}\">",
                escape_html(&draft.template)
            )
        } else {
            String::new()
        },
    )
}

pub fn render_error(error: &BotCreateError, draft: &DraftFields) -> String {
    let mut extra = String::new();
    match error {
        BotCreateError::NameCollision { suggestions, .. } if !suggestions.is_empty() => {
            extra.push_str("<div class=\"bot-create-suggestions\" data-i18n=\"cloud-bot-suggestions\">Try one of these names:</div><ul>");
            for suggestion in suggestions {
                extra.push_str(&format!(
                    "<li><button type=\"button\" data-bot-create-suggestion=\"{}\">{}</button></li>",
                    escape_html(suggestion),
                    escape_html(suggestion)
                ));
            }
            extra.push_str("</ul>");
        }
        BotCreateError::QuotaExceeded { comparison, .. } => {
            if let Some(comparison) = comparison {
                extra.push_str(&comparison_html(comparison));
            }
        }
        BotCreateError::OwnerRequired { .. } => {
            extra.push_str("<p data-i18n=\"cloud-bot-owner-required\">Ask a workspace owner or administrator to create this bot.</p>");
        }
        _ => {}
    }
    let retry = matches!(error, BotCreateError::CleanupPending)
        .then(|| {
            format!(
                "<form hx-post=\"/cloud/partials/bots/create\" hx-target=\"#bot-sheet\" hx-swap=\"innerHTML\" hx-sync=\"this:drop\">\
                 {}<input type=\"hidden\" name=\"retry\" value=\"1\">\
                 <button type=\"submit\" data-i18n=\"cloud-bot-retry\">Retry</button></form>",
                draft_inputs(draft, true)
            )
        })
        .unwrap_or_default();
    format!(
        "<div class=\"bot-create-error\" role=\"alert\" data-error-code=\"{code}\">\
           <p>{message}</p>{extra}{retry}\
           <form hx-post=\"/cloud/partials/bots/create\" hx-target=\"#bot-sheet\" hx-swap=\"innerHTML\" hx-sync=\"this:drop\">\
             {inputs}\
             <label for=\"new-bot\" data-i18n=\"cloud-bot-name\">Bot name</label>\
             <input id=\"new-bot\" name=\"bot_name\" required value=\"{name}\" data-bot-create-name>\
             <label for=\"bot-template\" data-i18n=\"cloud-bot-template\">Template</label>\
             <input id=\"bot-template\" name=\"template\" value=\"{template}\">\
             <div class=\"bot-create-actions\">\
               <button type=\"submit\" data-i18n=\"cloud-create-bot\">Create bot</button>\
               <button type=\"button\" data-bot-create-cancel data-i18n=\"cloud-bot-cancel\">Cancel</button>\
             </div>\
           </form>\
         </div>",
        code = escape_html(error.code()),
        message = escape_html(&error.message()),
        inputs = draft_inputs(draft, false),
        name = escape_html(&draft.bot_name),
        template = escape_html(&draft.template),
    )
}

pub fn render_not_found() -> String {
    "<p role=\"alert\" data-i18n=\"cloud-bot-not-found\">That bot creation was not found in this workspace.</p>".to_string()
}

fn initial(name: &str) -> String {
    name.chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "B".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creation_context(at_limit: bool) -> CreationContext {
        let branch_id = Uuid::new_v4();
        CreationContext {
            seller: SellerSummary { id: None, name: "Seller".into() },
            organization: OrganizationSummary { id: Uuid::new_v4(), name: "Org".into(), slug: "org".into() },
            branch: BranchSummary { id: branch_id, name: "main".into(), slug: "main".into() },
            workspace: WorkspaceSummary { id: Some(Uuid::new_v4()), name: "Workspace".into(), branch_id },
            capability: CreationCapability { can_create: true, role: "owner".into(), owner_action: None },
            plan: PlanSummary { id: "free".into(), display_name: "Free".into() },
            allowance: BotAllowance { plan_id: "free".into(), limit: Some(1), used: u64::from(at_limit), pending: 0, remaining: Some(u64::from(!at_limit)), at_limit },
            recommended_template: "core/default.gbai".into(),
            templates: vec![TemplateOption { id: "core/default.gbai".into(), label: "Default".into(), recommended: true }],
            comparison: None,
            creation_id: Uuid::new_v4(),
        }
    }

    #[test]
    fn sheet_disables_create_when_bot_quota_is_exhausted() {
        let exhausted = render_sheet(&creation_context(true));
        assert!(exhausted.contains("<button type=\"submit\" disabled data-i18n=\"cloud-create-bot\">"));

        let available = render_sheet(&creation_context(false));
        assert!(available.contains("<button type=\"submit\" data-i18n=\"cloud-create-bot\">"));
        assert!(!available.contains("<button type=\"submit\" disabled"));
    }

    #[test]
    fn html_escaping_covers_markup_and_attributes() {
        assert_eq!(
            escape_html("<img src=\"x\" onerror='y'>&"),
            "&lt;img src=&quot;x&quot; onerror=&#39;y&#39;&gt;&amp;"
        );
    }

    #[test]
    fn pending_and_failed_tiles_expose_status_and_retry_contract() {
        let now = chrono::Utc::now();
        let creation = BotCreation {
            creation_id: uuid::Uuid::new_v4(),
            status: STATUS_PENDING.to_string(),
            bot_id: uuid::Uuid::new_v4(),
            bot_name: "Zephyr".to_string(),
            bot_slug: "zephyr".to_string(),
            workspace_id: None,
            workspace_name: Some("Workspace".to_string()),
            template: Some("core/default.gbai".to_string()),
            error_code: None,
            reserved_slot: true,
            retryable: false,
            open_url: None,
            created_at: now,
            ready_at: None,
        };
        let pending = render_pending(&creation);
        assert!(pending.contains("hx-get=\"/cloud/partials/bots/status/"));
        assert!(pending.contains("Preparing your bot"));
        let mut failed = creation.clone();
        failed.status = STATUS_FAILED.to_string();
        failed.retryable = true;
        failed.error_code = Some("storage_failed".to_string());
        let fragment = render_failed(&failed);
        assert!(fragment.contains("name=\"creation_id\""));
        assert!(fragment.contains("name=\"retry\" value=\"1\""));
        assert!(fragment.contains("Retry"));
    }

    #[test]
    fn ready_tile_has_a_single_clean_open_link_and_focus_target() {
        let creation = BotCreation {
            creation_id: uuid::Uuid::new_v4(),
            status: STATUS_READY.to_string(),
            bot_id: uuid::Uuid::new_v4(),
            bot_name: "Zephyr".to_string(),
            bot_slug: "zephyr".to_string(),
            workspace_id: Some(uuid::Uuid::new_v4()),
            workspace_name: Some("Workspace".to_string()),
            template: None,
            error_code: None,
            reserved_slot: true,
            retryable: false,
            open_url: Some("https://acme.generalbots.org/chat/zephyr".to_string()),
            created_at: chrono::Utc::now(),
            ready_at: Some(chrono::Utc::now()),
        };
        let fragment = render_ready(&creation);
        assert!(fragment.contains("https://acme.generalbots.org/chat/zephyr"));
        assert!(fragment.contains("id=\"open-bot-"));
        assert!(fragment.contains("data-autofocus"));
        assert!(!fragment.contains("token="));
    }

    #[test]
    fn error_fragment_preserves_the_non_secret_draft_and_suggestions() {
        let error = BotCreateError::NameCollision {
            name: "zephyr".to_string(),
            suggestions: vec!["zephyr-2".to_string()],
        };
        let draft = DraftFields {
            creation_id: Some(uuid::Uuid::new_v4()),
            bot_name: "zephyr".to_string(),
            template: "core/default.gbai".to_string(),
            workspace_id: Some(uuid::Uuid::new_v4()),
        };
        let html = render_error(&error, &draft);
        assert!(html.contains("role=\"alert\""));
        assert!(html.contains("data-bot-create-suggestion=\"zephyr-2\""));
        assert!(html.contains("value=\"zephyr\""));
        assert!(!html.contains("password"));
        assert!(!html.contains("token"));
    }
}
