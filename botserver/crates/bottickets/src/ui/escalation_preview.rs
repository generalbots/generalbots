use super::*;
use chrono::{DateTime, Duration};

/// #4112 — default acknowledgment window offered by the escalation preview.
/// The request transition is recorded by the client episode; the server only
/// renders the policy facts and the deadline a request would carry right now.
const DEFAULT_ACK_MINUTES: i64 = 5;

/// Named fallback used when the case has no team assignment. The preview must
/// say explicitly where an unaccepted escalation lands instead of implying
/// that the current owner keeps it forever.
const NEXT_TEAM: &str = "tier-1";
const FALLBACK_TEAM: &str = "tier-2";

#[derive(Debug, serde::Deserialize)]
pub struct EscalationPreviewQuery {
    pub ack_minutes: Option<i64>,
}

/// Read-only escalation facts rendered by `GET /api/ui/tickets/:id/escalation`.
/// The interactive episode (requested → accepted | expired | superseded) lives
/// in `tickets-escalation.js`, keyed by case, obligation and policy revision.
struct EscalationPlan {
    case_id: Uuid,
    obligation: &'static str,
    policy_revision: String,
    trigger: &'static str,
    owner: String,
    next_team: String,
    fallback_team: String,
    ack_minutes: i64,
    ack_due_at: DateTime<ChronoUtc>,
    customer_deadline: DateTime<ChronoUtc>,
}

fn default_hours(priority: &str) -> (i64, i64) {
    match priority {
        "urgent" => (1, 4),
        "high" => (4, 24),
        "medium" => (8, 72),
        _ => (24, 120),
    }
}

fn find_policy<'a>(
    policies: &'a [crate::TicketSlaPolicy],
    priority: &str,
) -> Option<&'a crate::TicketSlaPolicy> {
    policies
        .iter()
        .find(|policy| policy.priority.eq_ignore_ascii_case(priority))
}

fn policy_hours(policies: &[crate::TicketSlaPolicy], priority: &str) -> (i64, i64) {
    let defaults = default_hours(priority);
    match find_policy(policies, priority) {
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

/// The episode is keyed by case, active obligation and policy revision, so a
/// policy edit starts a new episode instead of silently changing the old one.
fn policy_revision(policies: &[crate::TicketSlaPolicy], priority: &str) -> String {
    match find_policy(policies, priority) {
        Some(policy) => format!("p{}", policy.id.simple()),
        None => String::from("default"),
    }
}

fn plan_for(
    ticket: &SupportTicket,
    policies: &[crate::TicketSlaPolicy],
    now: DateTime<ChronoUtc>,
    ack_minutes: i64,
) -> EscalationPlan {
    let (response_hours, resolution_hours) = policy_hours(policies, &ticket.priority);
    let response_deadline = ticket.created_at + Duration::hours(response_hours);
    let resolution_deadline = ticket
        .due_date
        .unwrap_or_else(|| ticket.created_at + Duration::hours(resolution_hours));
    let response_met = ticket.first_response_at.is_some();
    // First response owns the episode only while it is still outstanding and
    // its target comes first. The customer deadline (resolution target or the
    // manual promise) is preserved unchanged in every branch.
    let (obligation, trigger) = if !response_met && response_deadline <= resolution_deadline {
        ("first_response", "first_response_at_risk")
    } else {
        ("resolution", "resolution_at_risk")
    };
    let ack_minutes = ack_minutes.clamp(1, 120);
    let owner = ticket
        .assignee_id
        .map(|id| id.to_string())
        .unwrap_or_default();
    let next_team = ticket
        .team_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| String::from(NEXT_TEAM));
    EscalationPlan {
        case_id: ticket.id,
        obligation,
        policy_revision: policy_revision(policies, &ticket.priority),
        trigger,
        owner,
        next_team,
        fallback_team: String::from(FALLBACK_TEAM),
        ack_minutes,
        ack_due_at: now + Duration::minutes(ack_minutes),
        customer_deadline: resolution_deadline,
    }
}

fn trigger_key(trigger: &str) -> &'static str {
    if trigger == "resolution_at_risk" {
        "tickets-escalation-trigger-resolution"
    } else {
        "tickets-escalation-trigger-first-response"
    }
}

fn obligation_key(obligation: &str) -> &'static str {
    if obligation == "resolution" {
        "tickets-escalation-obligation-resolution"
    } else {
        "tickets-escalation-obligation-first-response"
    }
}

fn owner_state(owner: &str) -> &'static str {
    if owner.is_empty() {
        "unassigned"
    } else {
        "assigned"
    }
}

fn owner_html(owner: &str) -> String {
    if owner.is_empty() {
        String::from("<dd data-i18n=\"tickets-escalation-unassigned\">Unassigned</dd>")
    } else {
        format!("<dd data-escalation-value=\"owner\">{}</dd>", html_escape(owner))
    }
}

fn time_html(value: DateTime<ChronoUtc>) -> String {
    format!(
        "<time datetime=\"{}\">{}</time>",
        value.to_rfc3339(),
        value.format("%Y-%m-%d %H:%M:%S UTC"),
    )
}

fn render_plan(plan: &EscalationPlan) -> String {
    format!(
        "<section class=\"ticket-escalation\" id=\"ticket-escalation\" role=\"group\" \
        aria-label=\"Escalation preview\" data-i18n-aria-label=\"tickets-escalation-label\" \
        data-escalation-case=\"{case}\" data-escalation-obligation=\"{obligation}\" \
        data-escalation-policy-revision=\"{revision}\" data-escalation-trigger=\"{trigger}\" \
        data-escalation-owner=\"{owner}\" data-escalation-owner-state=\"{owner_state}\" \
        data-escalation-next-team=\"{next_team}\" data-escalation-fallback-team=\"{fallback}\" \
        data-escalation-ack-minutes=\"{ack_minutes}\" data-escalation-ack-due-at=\"{ack_due}\" \
        data-escalation-customer-deadline=\"{customer}\" data-escalation-coverage=\"unavailable\" \
        data-escalation-state=\"idle\">\
        <header class=\"ticket-escalation-head\">\
        <h3 data-i18n=\"tickets-escalation-title\">Escalation preview</h3>\
        <button type=\"button\" class=\"btn btn-sm ticket-escalation-close\" \
        data-escalation-action=\"close\" data-i18n=\"tickets-escalation-close\">Close preview</button>\
        </header>\
        <p class=\"ticket-escalation-state\" data-state=\"idle\" role=\"status\" aria-live=\"polite\">\
        <span data-i18n=\"tickets-escalation-state-idle\">Ready to request</span></p>\
        <dl class=\"ticket-escalation-facts\">\
        <div class=\"ticket-escalation-fact\">\
        <dt data-i18n=\"tickets-escalation-trigger\">Policy trigger</dt>\
        <dd data-i18n=\"{trigger_key}\">{trigger_text}</dd>\
        </div>\
        <div class=\"ticket-escalation-fact\">\
        <dt data-i18n=\"tickets-escalation-obligation\">Active obligation</dt>\
        <dd data-i18n=\"{obligation_key}\">{obligation_text}</dd>\
        </div>\
        <div class=\"ticket-escalation-fact\">\
        <dt data-i18n=\"tickets-escalation-owner\">Responsible until acceptance</dt>\
        {owner}\
        </div>\
        <div class=\"ticket-escalation-fact\">\
        <dt data-i18n=\"tickets-escalation-next-team\">Next eligible team</dt>\
        <dd data-escalation-value=\"next-team\">{next_team_text}</dd>\
        </div>\
        <div class=\"ticket-escalation-fact\">\
        <dt data-i18n=\"tickets-escalation-ack-deadline\">Acknowledgment deadline</dt>\
        <dd>{ack_due_text}</dd>\
        </div>\
        <div class=\"ticket-escalation-fact\">\
        <dt data-i18n=\"tickets-escalation-customer-deadline\">Customer deadline (unchanged)</dt>\
        <dd>{customer_text}</dd>\
        </div>\
        <div class=\"ticket-escalation-fact\">\
        <dt data-i18n=\"tickets-escalation-fallback\">Fallback</dt>\
        <dd data-escalation-value=\"fallback\">{fallback_text}</dd>\
        </div>\
        </dl>\
        <p class=\"ticket-escalation-coverage\" data-coverage=\"unavailable\">\
        <strong data-i18n=\"tickets-escalation-coverage\">Coverage</strong> \
        <span data-i18n=\"tickets-escalation-coverage-unavailable\">No second-line coverage is available in this window.</span></p>\
        <p class=\"ticket-escalation-fallback-note\" data-i18n=\"tickets-escalation-fallback-note\">\
        If nobody accepts in time, the fallback team receives the case.</p>\
        <div class=\"ticket-escalation-actions\">\
        <button type=\"button\" class=\"btn btn-primary\" data-escalation-action=\"request\" \
        data-i18n=\"tickets-escalation-request\">Request escalation</button>\
        <button type=\"button\" class=\"btn btn-secondary\" data-escalation-action=\"acknowledge\" \
        data-i18n=\"tickets-escalation-acknowledge\">Acknowledge</button>\
        <button type=\"button\" class=\"btn btn-secondary\" data-escalation-action=\"refresh\" \
        data-i18n=\"tickets-escalation-refresh\">Check deadline</button>\
        </div>\
        <p class=\"ticket-escalation-status\" role=\"status\" aria-live=\"polite\"></p>\
        </section>",
        case = plan.case_id,
        obligation = plan.obligation,
        revision = html_escape(&plan.policy_revision),
        trigger = plan.trigger,
        trigger_key = trigger_key(plan.trigger),
        trigger_text = if plan.trigger == "resolution_at_risk" {
            "Resolution at risk"
        } else {
            "First response at risk"
        },
        obligation_key = obligation_key(plan.obligation),
        obligation_text = if plan.obligation == "resolution" {
            "Resolution"
        } else {
            "First response"
        },
        owner = owner_html(&plan.owner),
        owner_state = owner_state(&plan.owner),
        next_team = html_escape(&plan.next_team),
        next_team_text = html_escape(&plan.next_team),
        fallback = html_escape(&plan.fallback_team),
        fallback_text = html_escape(&plan.fallback_team),
        ack_minutes = plan.ack_minutes,
        ack_due = plan.ack_due_at.to_rfc3339(),
        ack_due_text = time_html(plan.ack_due_at),
        customer = plan.customer_deadline.to_rfc3339(),
        customer_text = time_html(plan.customer_deadline),
    )
}

pub(super) async fn handle_escalation_preview(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Query(query): Query<EscalationPreviewQuery>,
) -> impl IntoResponse {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "⏱",
            "Escalation unavailable",
            "Unable to load the escalation preview",
        ));
    };

    let branch_id = tenant_branch(&state, &headers, &mut conn);

    let ticket: Result<SupportTicket, _> = scoped_ticket(id, branch_id).first(&mut conn);
    let Ok(ticket) = ticket else {
        return Html(render_empty_state("❌", "Not found", "Ticket not found"));
    };

    let policies: Vec<crate::TicketSlaPolicy> = match ticket_sla_policies::table
        .filter(ticket_sla_policies::branch_id.eq(Some(branch_id)))
        .filter(ticket_sla_policies::is_active.eq(true))
        .load(&mut conn)
    {
        Ok(policies) => policies,
        Err(error) => {
            log::error!("Failed to load SLA policies for the escalation preview: {error}");
            Vec::new()
        }
    };

    let ack_minutes = query.ack_minutes.unwrap_or(DEFAULT_ACK_MINUTES);
    let plan = plan_for(&ticket, &policies, ChronoUtc::now(), ack_minutes);
    Html(render_plan(&plan))
}
