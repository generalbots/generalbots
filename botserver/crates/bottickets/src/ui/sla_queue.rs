use super::*;
use chrono::Duration;

/// A case counts as at risk when its next deadline is within four hours.
const AT_RISK_MINUTES: i64 = 240;

/// #3515 — triage view of the open queue. A case is ordered by the first
/// deadline it still has to meet: the first-response target while nobody has
/// answered, the resolution target afterwards. `due_date` overrides the
/// policy-derived resolution target because a manual promise must win.
#[derive(Debug, serde::Deserialize)]
pub struct SlaQueueQuery {
    pub scope: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlaState {
    Breached,
    AtRisk,
    OnTrack,
}

impl SlaState {
    pub(super) fn key(self) -> &'static str {
        match self {
            SlaState::Breached => "breached",
            SlaState::AtRisk => "at_risk",
            SlaState::OnTrack => "on_track",
        }
    }
}

pub(super) struct QueueEntry {
    id: Uuid,
    number: String,
    subject: String,
    priority: String,
    status: String,
    assigned: bool,
    due: Option<chrono::DateTime<ChronoUtc>>,
    pub(super) deadline: chrono::DateTime<ChronoUtc>,
    pub(super) kind: &'static str,
    pub(super) state: SlaState,
    remaining: Duration,
}

/// SLA targets by priority when no policy row exists for the branch.
fn default_hours(priority: &str) -> (i64, i64) {
    match priority {
        "urgent" => (1, 4),
        "high" => (4, 24),
        "medium" => (8, 72),
        _ => (24, 120),
    }
}

fn policy_hours(policies: &[crate::TicketSlaPolicy], priority: &str) -> (i64, i64) {
    let defaults = default_hours(priority);
    match policies
        .iter()
        .find(|policy| policy.priority.eq_ignore_ascii_case(priority))
    {
        Some(policy) => (
            if policy.first_response_hours > 0 {
                i64::from(policy.first_response_hours)
            } else {
                defaults.0
            },
            if policy.resolution_hours > 0 {
                i64::from(policy.resolution_hours)
            } else {
                defaults.1
            },
        ),
        None => defaults,
    }
}

fn format_minutes(total: i64) -> String {
    let total = total.max(0);
    let hours = total / 60;
    let minutes = total % 60;
    if hours == 0 {
        format!("{minutes}m")
    } else {
        format!("{hours}h {minutes:02}m")
    }
}

pub(super) fn queue_entry(
    ticket: &SupportTicket,
    policies: &[crate::TicketSlaPolicy],
    now: chrono::DateTime<ChronoUtc>,
) -> QueueEntry {
    let (response_hours, resolution_hours) = policy_hours(policies, &ticket.priority);
    let response_deadline = ticket.created_at + Duration::hours(response_hours);
    let resolution_deadline = ticket
        .due_date
        .unwrap_or_else(|| ticket.created_at + Duration::hours(resolution_hours));
    let response_met = ticket.first_response_at.is_some();
    let (deadline, kind) = if !response_met && response_deadline <= resolution_deadline {
        (response_deadline, "response")
    } else {
        (resolution_deadline, "resolution")
    };
    let remaining = deadline - now;
    // The deadline itself is due now. Only a strictly past target breaches.
    let state = if remaining < Duration::zero() {
        SlaState::Breached
    } else if remaining <= Duration::minutes(AT_RISK_MINUTES) {
        SlaState::AtRisk
    } else {
        SlaState::OnTrack
    };
    QueueEntry {
        id: ticket.id,
        number: ticket.ticket_number.clone(),
        subject: ticket.subject.clone(),
        priority: ticket.priority.clone(),
        status: ticket.status.clone(),
        assigned: ticket.assignee_id.is_some(),
        due: ticket.due_date,
        deadline,
        kind,
        state,
        remaining,
    }
}

fn ordered_entries(
    tickets: &[SupportTicket],
    policies: &[crate::TicketSlaPolicy],
    now: chrono::DateTime<ChronoUtc>,
) -> Vec<QueueEntry> {
    let mut entries: Vec<_> = tickets
        .iter()
        .map(|ticket| queue_entry(ticket, policies, now))
        .collect();
    entries.sort_by_key(|entry| entry.deadline);
    entries
}

pub(super) fn state_badge(state: SlaState) -> &'static str {
    match state {
        SlaState::Breached => {
            "<span class=\"sla-state-badge breached\" data-i18n=\"tickets-queue-breached\">Breached</span>"
        }
        SlaState::AtRisk => {
            "<span class=\"sla-state-badge at-risk\" data-i18n=\"tickets-queue-at-risk\">At risk</span>"
        }
        SlaState::OnTrack => {
            "<span class=\"sla-state-badge on-track\" data-i18n=\"tickets-queue-on-track\">On track</span>"
        }
    }
}

fn render_remaining(remaining: Duration) -> String {
    let minutes = remaining.num_minutes();
    if remaining == Duration::zero() {
        return "<span data-i18n=\"tickets-queue-due-now\">Due now</span>".into();
    }
    match minutes {
        0 if remaining < Duration::zero() =>
            "<span data-i18n=\"tickets-queue-under-minute-late\">Less than 1 minute overdue</span>".into(),
        0 =>
            "<span data-i18n=\"tickets-queue-under-minute-left\">Less than 1 minute left</span>".into(),
        minutes if minutes < 0 => format!("\u{2212}{}", format_minutes(-minutes)),
        minutes => format_minutes(minutes),
    }
}

fn render_entry(entry: &QueueEntry, visible: bool) -> String {
    let kind = if entry.kind == "response" {
        "<span data-i18n=\"tickets-queue-response-due\">Response due</span>"
    } else {
        "<span data-i18n=\"tickets-queue-resolution-due\">Resolution due</span>"
    };
    let owner = if entry.assigned {
        "<span data-i18n=\"tickets-queue-assigned\">Assigned</span>"
    } else {
        "<span data-i18n=\"tickets-context-unassigned\">Unassigned</span>"
    };
    let assignee_state = if entry.assigned { "assigned" } else { "unassigned" };
    format!(
        "<li class=\"sla-queue-item\" data-id=\"{id}\" data-state=\"{state}\" \
        data-priority=\"{priority}\" data-status=\"{status}\" data-due=\"{due}\" \
        data-assignee=\"{assignee_state}\"{hidden}>\
        <button type=\"button\" class=\"sla-queue-open\" data-ticket-id=\"{id}\">\
        <span class=\"sla-queue-top\">\
        <span class=\"ticket-number\">{number}</span>\
        {badge}\
        <span class=\"sla-queue-wait\">{wait}</span>\
        </span>\
        <span class=\"sla-queue-subject\">{subject}</span>\
        <span class=\"sla-queue-meta\">{kind} <time datetime=\"{deadline}\">{deadline_text}</time> \u{00b7} {owner}</span>\
        </button>\
        </li>",
        id = entry.id,
        state = entry.state.key(),
        priority = html_escape(&entry.priority),
        status = html_escape(&entry.status),
        due = entry
            .due
            .map(|value| value.to_rfc3339())
            .unwrap_or_default(),
        number = html_escape(&entry.number),
        badge = state_badge(entry.state),
        wait = render_remaining(entry.remaining),
        deadline = entry.deadline.to_rfc3339(),
        deadline_text = entry.deadline.format("%Y-%m-%d %H:%M:%S UTC"),
        hidden = if visible { "" } else { " hidden" },
        subject = html_escape(&entry.subject),
        kind = kind,
        owner = owner,
        assignee_state = assignee_state,
    )
}

fn render_queue(entries: &[QueueEntry], scope: &str) -> String {
    let breached = entries
        .iter()
        .filter(|entry| entry.state == SlaState::Breached)
        .count();
    let at_risk = entries
        .iter()
        .filter(|entry| entry.state == SlaState::AtRisk)
        .count();
    let on_track = entries
        .iter()
        .filter(|entry| entry.state == SlaState::OnTrack)
        .count();

    let mut html = format!(
        "<div class=\"sla-queue\" data-active-scope=\"{scope}\">\
        <div class=\"sla-queue-filters\" role=\"group\" \
        data-i18n-aria-label=\"tickets-queue-label\" aria-label=\"SLA queue\">\
        <button type=\"button\" data-scope=\"all\" aria-pressed=\"{all_active}\">\
        <strong>{total}</strong> <span data-i18n=\"tickets-queue-all\">All</span></button>\
        <button type=\"button\" data-scope=\"breached\" aria-pressed=\"{breached_active}\">\
        <strong>{breached}</strong> <span data-i18n=\"tickets-queue-breached\">Breached</span></button>\
        <button type=\"button\" data-scope=\"at_risk\" aria-pressed=\"{risk_active}\">\
        <strong>{at_risk}</strong> <span data-i18n=\"tickets-queue-at-risk\">At risk</span></button>\
        <button type=\"button\" data-scope=\"on_track\" aria-pressed=\"{track_active}\">\
        <strong>{on_track}</strong> <span data-i18n=\"tickets-queue-on-track\">On track</span></button>\
        </div>",
        scope = html_escape(scope),
        all_active = scope == "all",
        breached_active = scope == "breached",
        risk_active = scope == "at_risk",
        track_active = scope == "on_track",
        total = entries.len(),
        breached = breached,
        at_risk = at_risk,
        on_track = on_track,
    );

    let has_visible = entries
        .iter()
        .any(|entry| scope == "all" || entry.state.key() == scope);
    let empty_attr = if has_visible { " hidden" } else { "" };
    html.push_str(&format!(
        "<p class=\"sla-queue-empty\" role=\"status\" aria-live=\"polite\" \
        data-i18n=\"tickets-queue-empty\"{empty_attr}>Nothing in this queue</p>",
    ));
    html.push_str("<ol class=\"sla-queue-list\">");
    for entry in entries {
        html.push_str(&render_entry(entry, scope == "all" || entry.state.key() == scope));
    }
    html.push_str("</ol>");
    html.push_str("</div>");
    html
}

pub(super) async fn handle_sla_queue(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Query(query): Query<SlaQueueQuery>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "⏱",
            "<span data-i18n=\"tickets-queue-unavailable-title\">Queue unavailable</span>",
            "<span data-i18n=\"tickets-queue-unavailable-desc\">Unable to load the SLA queue</span>",
        ));
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let policies: Vec<crate::TicketSlaPolicy> = match ticket_sla_policies::table
        .filter(ticket_sla_policies::branch_id.eq(Some(branch_id)))
        .filter(ticket_sla_policies::is_active.eq(true))
        .load(&mut conn)
    {
        Ok(policies) => policies,
        Err(error) => {
            log::error!("Failed to load SLA policies for the queue: {error}");
            Vec::new()
        }
    };

    let tickets: Vec<SupportTicket> = match support_tickets::table
        .filter(support_tickets::branch_id.eq(branch_id))
        .filter(support_tickets::record_type.eq("ticket"))
        .filter(support_tickets::status.ne("resolved"))
        .filter(support_tickets::status.ne("closed"))
        .order(support_tickets::created_at.asc())
        .limit(200)
        .load(&mut conn)
    {
        Ok(tickets) => tickets,
        Err(error) => {
            log::error!("Failed to load tickets for the SLA queue: {error}");
            Vec::new()
        }
    };

    let entries = ordered_entries(&tickets, &policies, ChronoUtc::now());

    let scope = match query.scope.as_deref() {
        Some("breached") => "breached",
        Some("at_risk") => "at_risk",
        Some("on_track") => "on_track",
        _ => "all",
    };

    Html(render_queue(&entries, scope))
}

#[cfg(test)]
#[path = "sla_queue_tests.rs"]
mod tests;
