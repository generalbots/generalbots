//! Server-rendered related-record panel for a conversation (#3486).
//!
//! Every label carries `data-i18n` plus its English fallback, so the panel is
//! translated when the catalogue loads and still readable without JavaScript.
//! Opening a record happens in a new tab with a `return` parameter, so the
//! reader always finds the conversation again.

use std::fmt::Write;

use crate::mail_context::{ContextData, RecordKind, RecordRow, KINDS};

fn escape(value: &str) -> String {
    botsecurity_core::validation::sanitize_html(value)
}

/// Percent-encodes a value placed in a query parameter (the `return` path).
fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn kind_key(kind: &str) -> &'static str {
    match kind {
        "account" => "mail-related-account",
        "opportunity" => "mail-related-opportunity",
        "ticket" => "mail-related-ticket",
        _ => "mail-related-contact",
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "account" => "Account",
        "opportunity" => "Opportunity",
        "ticket" => "Ticket",
        _ => "Contact",
    }
}

/// The compact panel inserted under the conversation's reply actions.
pub fn panel_html(context: &ContextData, folder: &str, notice: Option<&str>) -> String {
    let thread = context.thread_id;
    let folder = escape(folder);
    let mut html = format!(
        r##"<section class="mail-thread-context" data-thread-id="{thread}" aria-label="Related records"><div class="mail-context-head"><h3 data-i18n="mail-related-title">Related records</h3><span class="mail-context-note" data-i18n="mail-related-note">Only what this conversation already shows — Bcc and tracking stay private.</span></div>"##,
        thread = thread,
    );
    if let Some(notice) = notice {
        if let Err(error) = write!(
            html,
            r#"<p class="mail-context-notice" role="status" aria-live="polite">{}</p>"#,
            escape(notice)
        ) {
            log::warn!("Failed to render the context notice: {error}");
        }
    }
    html.push_str(&assist_html(context));
    html.push_str(&linked_html(context, &folder));
    html.push_str(&search_html(thread, &context.contact_matches));
    html.push_str(&audit_html(context));
    html.push_str("</section>");
    html
}

/// "Ask about this thread" launcher: editable intent and reference plus the
/// message scope. The buttons call `MailContext.assist(mode)`.
fn assist_html(context: &ContextData) -> String {
    let thread = context.thread_id;
    let reference = escape(&context.participants.join("; "));
    let mut scope = String::new();
    for (index, message) in context.messages.iter().enumerate() {
        let checked = if index == 0 { " checked" } else { "" };
        if let Err(error) = write!(
            scope,
            r#"<label class="mail-assist-scope-item"><input type="checkbox" class="mail-assist-scope" value="{id}"{checked} /><span>{label}</span></label>"#,
            id = message.id,
            checked = checked,
            label = escape(&message.label),
        ) {
            log::warn!("Failed to render a message scope row: {error}");
        }
    }
    let mut html = format!(
        r##"<div class="mail-assist-launcher" data-thread-id="{thread}"><div class="mail-assist-launcher-head"><h4 data-i18n="mail-assist-title">Ask about this thread</h4><span class="mail-assist-scope-note" data-i18n="mail-assist-scope-note">Only the messages you tick are read; Bcc and tracking stay out.</span></div><label class="mail-assist-field"><span data-i18n="mail-assist-intent">Intent</span><textarea class="mail-assist-intent" rows="2" data-i18n-placeholder="mail-assist-intent-placeholder" placeholder="What do you want to know or draft?"></textarea></label><label class="mail-assist-field"><span data-i18n="mail-assist-reference">Reference</span><input type="text" class="mail-assist-reference" value="{reference}" /></label><fieldset class="mail-assist-scope"><legend data-i18n="mail-assist-scope">Messages in scope</legend>{scope}</fieldset><div class="mail-assist-launcher-actions"><button type="button" class="btn-secondary" data-mode="ask" data-i18n="mail-assist-mode-ask">Ask about thread</button><button type="button" class="btn-secondary" data-mode="summarize" data-i18n="mail-assist-mode-summarize">Summarize</button><button type="button" class="btn-secondary" data-mode="commitments" data-i18n="mail-assist-mode-commitments">Find commitments</button><button type="button" class="btn-secondary" data-mode="draft" data-i18n="mail-assist-mode-draft">Draft reply</button></div><div id="mail-assist-result-{thread}" class="mail-assist-result" role="status" aria-live="polite"></div></div>"##,
        thread = thread,
        reference = reference,
        scope = scope,
    );
    // Follow-up actions prepare a destination; nothing is claimed as created.
    html.push_str(&format!(
        r##"<div class="mail-followup-launcher" data-thread-id="{thread}"><span class="mail-followup-label" data-i18n="mail-followup-title">Create from this conversation</span><button type="button" class="btn-secondary" data-followup="task" data-i18n="mail-followup-task">Task</button><button type="button" class="btn-secondary" data-followup="calendar" data-i18n="mail-followup-calendar">Calendar invitation</button><button type="button" class="btn-secondary" data-followup="meet" data-i18n="mail-followup-meet">Meet follow-up</button><button type="button" class="btn-secondary" data-followup="drive" data-i18n="mail-followup-drive">Drive copy</button><div id="mail-followup-result-{thread}" role="status" aria-live="polite"></div></div>"##
    ));
    html
}

fn linked_html(context: &ContextData, folder: &str) -> String {
    let active: Vec<_> = context.linked.iter().filter(|row| row.state == "linked").collect();
    if active.is_empty() {
        return r#"<p class="mail-context-empty" data-i18n="mail-related-none">No record linked yet. Search below to connect this thread.</p>"#.to_string();
    }
    let mut html = String::from(r#"<ul class="mail-context-links" role="list">"#);
    for row in active {
        let return_path = format!(
            "/mail?thread={}&folder={folder}",
            context.thread_id
        );
        let href = format!(
            "/xrm?record_type={}&record_id={}&return={}",
            escape(&row.kind),
            row.record_id,
            encode_component(&return_path)
        );
        if let Err(error) = write!(
            html,
            r##"<li class="mail-context-link" data-kind="{kind}" data-record-id="{id}"><a class="mail-context-open" href="{href}" target="_blank" rel="noopener noreferrer" data-return="{return_path}"><span class="mail-context-kind" data-i18n="{key}">{label}</span> <span class="mail-context-title">{title}</span></a><button type="button" class="mail-context-unlink" data-kind="{kind}" data-record-id="{id}" data-i18n="mail-related-unlink">Unlink</button></li>"##,
            kind = escape(&row.kind),
            key = kind_key(&row.kind),
            label = kind_label(&row.kind),
            id = row.record_id,
            href = href,
            return_path = escape(&return_path),
            title = escape(&row.title),
        ) {
            log::warn!("Failed to render a linked record: {error}");
        }
    }
    html.push_str("</ul>");
    html
}

fn search_html(thread: uuid::Uuid, matches: &[RecordRow]) -> String {
    let mut html = format!(
        r##"<div class="mail-context-search" data-thread-id="{thread}"><div class="mail-context-tabs" role="tablist">"##,
        thread = thread,
    );
    for kind in KINDS {
        if let Err(error) = write!(
            html,
            r##"<button type="button" role="tab" class="mail-context-tab" data-kind="{kind}" hx-get="/api/ui/email/thread/{thread}/records?kind={kind}" hx-target="#mail-related-results-{thread}" hx-swap="innerHTML" data-i18n="{key}">{label}</button>"##,
            kind = kind.as_str(),
            key = kind_key(kind.as_str()),
            label = kind_label(kind.as_str()),
        ) {
            log::warn!("Failed to render a record tab: {error}");
        }
    }
    if let Err(error) = write!(
        html,
        r#"</div><input type="search" class="mail-context-query" data-thread-id="{thread}" placeholder="Search this workspace" data-i18n-placeholder="mail-related-search-placeholder" aria-label="Search related records" /><div id="mail-related-results-{thread}" class="mail-context-results" role="status" aria-live="polite">"#
    ) {
        log::warn!("Failed to render the record search box: {error}");
    }
    if !matches.is_empty() {
        let rows_html = records_html(thread, RecordKind::Contact, matches);
        html.push_str(&rows_html);
    } else {
        html.push_str(r#"<span class="mail-context-hint" data-i18n="mail-related-hint">Choose a type and search the workspace.</span>"#);
    }
    html.push_str("</div></div>");
    html
}

/// Rows returned by the search tab.
pub fn records_html(thread: uuid::Uuid, kind: RecordKind, rows: &[RecordRow]) -> String {
    if rows.is_empty() {
        return r#"<p class="mail-context-empty" data-i18n="mail-related-no-match">No matching record in this workspace.</p>"#.to_string();
    }
    let mut html = String::from(r#"<ul class="mail-context-results-list" role="list">"#);
    for row in rows {
        if let Err(error) = write!(
            html,
            r##"<li><span class="mail-context-title">{title}</span><span class="mail-context-subtitle">{subtitle}</span><button type="button" class="mail-context-link-btn" data-kind="{kind}" data-record-id="{id}" data-thread="{thread}" data-i18n="mail-related-link">Link</button></li>"##,
            kind = kind.as_str(),
            id = row.id,
            thread = thread,
            title = escape(&row.title),
            subtitle = escape(&row.subtitle),
        ) {
            log::warn!("Failed to render a record search row: {error}");
        }
    }
    html.push_str("</ul>");
    html
}

fn audit_html(context: &ContextData) -> String {
    let history: Vec<_> = context.linked.iter().filter(|row| row.state != "linked").collect();
    if history.is_empty() {
        return String::new();
    }
    let mut html = String::from(
        r#"<details class="mail-context-audit"><summary data-i18n="mail-related-audit">Link history</summary><ul role="list">"#,
    );
    for row in history {
        if let Err(error) = write!(
            html,
            r#"<li><span data-i18n="{key}">{label}</span> <span class="mail-context-title">{title}</span> <span class="mail-context-subtitle">{at}</span></li>"#,
            key = kind_key(&row.kind),
            label = kind_label(&row.kind),
            title = escape(&row.title),
            at = escape(&row.linked_at),
        ) {
            log::warn!("Failed to render a link audit row: {error}");
        }
    }
    html.push_str("</ul></details>");
    html
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn context() -> ContextData {
        ContextData {
            thread_id: Uuid::nil(),
            account_id: Uuid::nil(),
            subject: "Budget".to_string(),
            participants: vec!["ana@example.com".to_string()],
            message_count: 2,
            messages: vec![
                crate::mail_context::ScopeMessage {
                    id: Uuid::nil(),
                    label: "2026-12-01T10:00:00+00:00 · ana@example.com".to_string(),
                },
            ],
            linked: vec![crate::mail_context::LinkRow {
                kind: "contact".to_string(),
                record_id: Uuid::nil(),
                title: "Ana Lima".to_string(),
                linked_at: "2026-12-01T10:00:00+00:00".to_string(),
                state: "linked".to_string(),
            }],
            contact_matches: vec![RecordRow {
                id: Uuid::nil(),
                title: "Ana Lima".to_string(),
                subtitle: "ana@example.com".to_string(),
            }],
        }
    }

    #[test]
    fn the_panel_names_the_record_and_offers_a_return_path() {
        let html = panel_html(&context(), "sent", None);
        assert!(html.contains("Ana Lima"), "{html}");
        assert!(html.contains("return=%2Fmail%3Fthread"), "{html}");
        assert!(html.contains("data-i18n=\"mail-related-title\""), "{html}");
        assert!(html.contains("data-i18n=\"mail-related-unlink\""), "{html}");
    }

    #[test]
    fn an_empty_search_explains_itself() {
        let html = records_html(Uuid::nil(), RecordKind::Ticket, &[]);
        assert!(html.contains("mail-related-no-match"), "{html}");
    }
}
