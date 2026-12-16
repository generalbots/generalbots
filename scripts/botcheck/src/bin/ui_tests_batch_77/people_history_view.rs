//! Rust port of the People relationship-history view and filters (#4114).

use crate::people_history_model as model;
use crate::people_history_model::{Entry, History};
use serde_json::json;
use std::collections::BTreeMap;

pub const HISTORY_KEYS: [&str; 42] = [
    "people-history-title", "people-history-subtitle", "people-history-latest", "people-history-next",
    "people-history-latest-none", "people-history-next-none", "people-history-filter-organization",
    "people-history-filter-source", "people-history-filter-outstanding", "people-history-all-organizations",
    "people-history-all-sources", "people-history-role-line", "people-history-role-only",
    "people-history-org-only", "people-history-no-role", "people-history-no-org",
    "people-history-undated", "people-history-concurrent", "people-history-role-unknown-undated",
    "people-history-kind-appointment", "people-history-kind-support", "people-history-kind-activity",
    "people-history-kind-email", "people-history-status-outstanding", "people-history-status-done",
    "people-history-mirror-note", "people-history-conflict-note", "people-history-source-link",
    "people-history-inspect-aria", "people-history-return", "people-history-load-more",
    "people-history-empty", "people-history-loading", "people-history-coverage-partial",
    "people-history-coverage-retry", "people-history-coverage-unlinked", "people-history-due",
    "people-history-count", "people-history-source-xrm", "people-history-source-tickets",
    "people-history-source-calendar", "people-history-source-marketing",
];

#[derive(Clone, Debug, Default)]
pub struct ViewState {
    pub organization: String,
    pub source: String,
    pub outstanding: bool,
    pub shown: usize,
    pub expanded_id: Option<String>,
    pub scroll_top: i64,
}

pub fn default_view() -> ViewState {
    ViewState {
        organization: "all".to_string(),
        source: "all".to_string(),
        outstanding: false,
        shown: 6,
        expanded_id: None,
        scroll_top: 0,
    }
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn role_line(entry: &Entry) -> String {
    let role = entry.role_name.clone();
    let org = entry.organization_name.clone();
    if entry.relation_code == "concurrent" {
        let roles = if org.is_empty() {
            role
        } else {
            format!("{role} ({org})")
        };
        return format!("Concurrent roles: {roles}");
    }
    if entry.at.is_none() {
        return "Role not applied to an undated event".to_string();
    }
    if !role.is_empty() && !org.is_empty() {
        return format!("{role} at {org}");
    }
    if !role.is_empty() {
        return format!("{role} (organization not recorded)");
    }
    if !org.is_empty() {
        return format!("{org} (role not recorded)");
    }
    "No role recorded \u{b7} Organization not recorded".to_string()
}

pub fn kind_label(entry: &Entry) -> String {
    let kind = if entry.kind.is_empty() {
        entry.origin.clone()
    } else {
        entry.kind.clone()
    }
    .to_lowercase();
    if entry.origin == "calendar" || kind.contains("appointment") || kind.contains("meeting") {
        return "Appointment".to_string();
    }
    if entry.origin == "tickets" || kind.contains("ticket") {
        return "Support case".to_string();
    }
    if entry.origin == "marketing"
        || kind.contains("email")
        || kind.contains("open")
        || kind.contains("click")
    {
        return "Email".to_string();
    }
    "Activity".to_string()
}

fn status_line(entry: &Entry) -> String {
    if entry.outstanding {
        "Open commitment".to_string()
    } else if entry.confirmed {
        "Confirmed".to_string()
    } else {
        String::new()
    }
}

pub fn summary_for(history: &History) -> (String, String) {
    let latest = match &history.latest {
        Some(entry) => format!(
            "Latest confirmed interaction: {} \u{b7} {}",
            model::date_label(entry.at),
            if entry.subject.is_empty() { kind_label(entry) } else { entry.subject.clone() }
        ),
        None => "Latest confirmed interaction: No confirmed interaction yet".to_string(),
    };
    let next = match &history.next {
        Some(entry) => format!(
            "Next open commitment: {} \u{b7} {}",
            model::date_label(entry.due_at.or(entry.at)),
            if entry.subject.is_empty() { kind_label(entry) } else { entry.subject.clone() }
        ),
        None => "Next open commitment: No open commitment".to_string(),
    };
    (latest, next)
}

fn source_label(source: &str) -> &'static str {
    match source {
        "xrm" => "CRM activities",
        "tickets" => "Support cases",
        "calendar" => "Calendar",
        "marketing" => "Marketing touches",
        _ => "Source",
    }
}

fn organization_name(entries: &[Entry], value: &str) -> String {
    for entry in entries {
        let key = if entry.organization_id.is_empty() {
            &entry.organization_name
        } else {
            &entry.organization_id
        };
        if key == value && !entry.organization_name.is_empty() {
            return entry.organization_name.clone();
        }
    }
    value.to_string()
}

fn entry_markup(entry: &Entry, view: &ViewState, latest_key: Option<&str>) -> String {
    let expanded = view.expanded_id.as_deref() == Some(entry.key.as_str());
    let latest = latest_key == Some(entry.key.as_str());
    let flag = status_line(entry);
    let flag_class = if entry.outstanding {
        " is-outstanding"
    } else if entry.confirmed {
        " is-confirmed"
    } else {
        ""
    };
    let latest_class = if latest { " is-latest" } else { "" };
    let detail_id: String = entry
        .key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' })
        .collect();
    let subject = if entry.subject.is_empty() {
        source_label(&entry.origin).to_string()
    } else {
        entry.subject.clone()
    };
    let date = model::date_label(entry.at);
    let kind = kind_label(entry);
    let role = role_line(entry);
    let flag_html = if flag.is_empty() {
        String::new()
    } else {
        format!("<span class=\"people-history-flag\">{}</span>", escape_html(&flag))
    };
    let mut html = format!(
        "<li class=\"people-history-item{flag_class}{latest_class}\" data-history-item=\"{}\" data-history-latest=\"{}\"><button type=\"button\" class=\"people-history-entry\" data-history-entry=\"{}\" aria-expanded=\"{}\" aria-controls=\"people-history-detail-{detail_id}\"><span class=\"people-history-date\">{}</span><span class=\"people-history-kind\">{}</span><span class=\"people-history-subject\">{}</span><span class=\"people-history-role\">{}</span>{flag_html}</button>",
        escape_html(&entry.key),
        if latest { "1" } else { "0" },
        escape_html(&entry.key),
        if expanded { "true" } else { "false" },
        escape_html(&date),
        escape_html(&kind),
        escape_html(&subject),
        escape_html(&role)
    );
    if expanded {
        html.push_str(&format!(
            "<div class=\"people-history-detail\" id=\"people-history-detail-{detail_id}\" role=\"region\">"
        ));
        if !entry.description.is_empty() {
            html.push_str(&format!("<p>{}</p>", escape_html(&entry.description)));
        }
        if entry.outstanding && entry.due_at.is_some() {
            html.push_str(&format!(
                "<p class=\"people-history-due\">Due {}</p>",
                escape_html(&model::date_label(entry.due_at))
            ));
        }
        if entry.cross_source && !entry.mirrors.is_empty() {
            let count = if entry.mirror_count > 0 {
                entry.mirror_count
            } else {
                entry.mirrors.len() + 1
            };
            html.push_str(&format!(
                "<p class=\"people-history-mirror\">Same record from {count} sources; showing the authoritative one.</p>"
            ));
        }
        if entry.conflict {
            html.push_str(
                "<p class=\"people-history-conflict\">Sources disagree; the authoritative record is shown.</p>",
            );
        }
        if !entry.source_url.is_empty() {
            html.push_str(&format!(
                "<a class=\"people-history-link\" href=\"{}\" target=\"_blank\" rel=\"noopener\">Open source record</a>",
                escape_html(&entry.source_url)
            ));
        }
        html.push_str(&format!(
            "<button type=\"button\" class=\"people-history-return\" data-history-return=\"{}\">Return to timeline</button></div>",
            escape_html(&entry.key)
        ));
    }
    html.push_str("</li>");
    html
}

pub fn render(history: &History, view: &ViewState) -> String {
    let entries = model::filter_entries(
        &history.entries,
        &view.organization,
        &view.source,
        view.outstanding,
    );
    let shown = view.shown.max(6);
    let (summary_latest, summary_next) = summary_for(history);
    let mut coverage = String::new();
    if history.partial {
        let names: Vec<&str> = history.failed.iter().map(|source| source_label(source)).collect();
        coverage.push_str(&format!(
            "<p class=\"people-history-coverage\" role=\"status\" aria-live=\"polite\">Partial history: {} could not be loaded. <button type=\"button\" class=\"people-history-retry\" data-history-retry>Retry</button></p>",
            escape_html(&names.join(", "))
        ));
    }
    if history.unlinked > 0 {
        coverage.push_str(&format!(
            "<p class=\"people-history-coverage\" role=\"status\" aria-live=\"polite\">{} records were not linked because they carry no explicit person identity.</p>",
            history.unlinked
        ));
    }
    let mut org_options = String::from("<option value=\"all\">All organizations</option>");
    for value in &history.organizations {
        let selected = if &view.organization == value { " selected" } else { "" };
        org_options.push_str(&format!(
            "<option value=\"{}\"{selected}>{}</option>",
            escape_html(value),
            escape_html(&organization_name(&history.entries, value))
        ));
    }
    let mut source_options = String::from("<option value=\"all\">All sources</option>");
    for source in model::SOURCE_ORDER {
        if !history.sources.iter().any(|item| item.id == source && item.count > 0) {
            continue;
        }
        let selected = if view.source == source { " selected" } else { "" };
        source_options.push_str(&format!(
            "<option value=\"{source}\"{selected}>{}</option>",
            source_label(source)
        ));
    }
    let list: String = entries
        .iter()
        .take(shown)
        .map(|entry| entry_markup(entry, view, history.latest.as_ref().map(|item| item.key.as_str())))
        .collect();
    let list_html = if list.is_empty() {
        "<p class=\"people-history-empty\" role=\"status\" aria-live=\"polite\">No relationship events for this person yet.</p>".to_string()
    } else {
        format!("<ol class=\"people-history-list\">{list}</ol>")
    };
    let more = if entries.len() > shown {
        "<button type=\"button\" class=\"people-history-more\" data-history-more>Load more</button>"
    } else {
        ""
    };
    let checked = if view.outstanding { " checked" } else { "" };
    format!(
        "<section class=\"people-history-section\" aria-labelledby=\"people-history-title\"><header class=\"people-history-head\"><h3 id=\"people-history-title\">Relationship history</h3><p class=\"people-history-subtitle\">Roles and commitments across organizations</p><p class=\"people-history-summary\">{}</p><p class=\"people-history-summary\">{}</p></header><div class=\"people-history-filters\" role=\"group\"><label>Organization<select data-history-filter=\"organization\">{org_options}</select></label><label>Source<select data-history-filter=\"source\">{source_options}</select></label><label class=\"people-history-check\"><input type=\"checkbox\" data-history-filter=\"outstanding\"{checked}> Outstanding only</label></div>{coverage}<p class=\"people-history-count\" role=\"status\" aria-live=\"polite\">{} events</p>{list_html}{more}</section>",
        escape_html(&summary_latest),
        escape_html(&summary_next),
        entries.len()
    )
}

pub fn write_view(
    session: &mut BTreeMap<String, String>,
    cache: &mut BTreeMap<String, ViewState>,
    contact_id: &str,
    view: &ViewState,
) {
    cache.insert(contact_id.to_string(), view.clone());
    let payload = json!({
        "filters": {
            "organization": view.organization,
            "source": view.source,
            "outstanding": view.outstanding,
        },
        "shown": view.shown,
        "expandedId": view.expanded_id,
        "scrollTop": view.scroll_top,
    });
    session.insert(
        format!("gb-people-relationship:{contact_id}"),
        payload.to_string(),
    );
}

pub fn read_view(
    session: &BTreeMap<String, String>,
    cache: &mut BTreeMap<String, ViewState>,
    contact_id: &str,
) -> ViewState {
    if let Some(saved) = cache.get(contact_id) {
        return saved.clone();
    }
    let mut view = default_view();
    if let Some(raw) = session.get(&format!("gb-people-relationship:{contact_id}")) {
        if let Ok(payload) = serde_json::from_str::<serde_json::Value>(raw) {
            if let Some(filters) = payload.get("filters") {
                if let Some(value) = filters.get("organization").and_then(serde_json::Value::as_str) {
                    view.organization = value.to_string();
                }
                if let Some(value) = filters.get("source").and_then(serde_json::Value::as_str) {
                    view.source = value.to_string();
                }
                view.outstanding = filters.get("outstanding").and_then(serde_json::Value::as_bool) == Some(true);
            }
            if let Some(shown) = payload.get("shown").and_then(serde_json::Value::as_u64) {
                if shown > 0 {
                    view.shown = shown as usize;
                }
            }
            view.expanded_id = payload.get("expandedId").and_then(serde_json::Value::as_str).map(str::to_string);
            view.scroll_top = payload.get("scrollTop").and_then(serde_json::Value::as_i64).unwrap_or(0);
        }
    }
    cache.insert(contact_id.to_string(), view.clone());
    view
}

pub fn source_urls(contact_id: &str) -> BTreeMap<&'static str, String> {
    let encoded: String = contact_id
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    let mut urls = BTreeMap::new();
    urls.insert("xrm", "/api/xrm/activities?limit=200".to_string());
    urls.insert("tickets", "/api/tickets?limit=200".to_string());
    urls.insert("calendar", format!("/contacts/{encoded}/events?limit=100"));
    urls.insert(
        "marketing",
        format!("/api/xrm/revenue/contacts/{encoded}/timeline"),
    );
    urls
}
