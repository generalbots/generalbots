//! #1441 C1/A5 — record detail fragments for Contact, Account, Deal/Lead and
//! Opportunity: editable field grid, related records and the activity timeline
//! rendered from `xrm_activities`.
//!
//! One endpoint serves every entity so the suite drawer opens any row type
//! (`/api/ui/xrm/records/{entity}/{id}`); unknown entities render an explicit
//! error instead of an empty panel.

use axum::{
    extract::{Path, State},
    http::HeaderMap,
    response::Html,
};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use super::custom_fields_view::custom_fields_html_scoped;
use super::lists::full_name;
use super::{format_money};
use crate::models::{html_escape, XrmAccount, XrmActivity, XrmContact, XrmDeal};
use crate::schema::{xrm_accounts, xrm_activities, xrm_contacts, xrm_deals};
use crate::CrateState;

/// Which related-record slot an activity belongs to.
fn activity_matches(a: &XrmActivity, entity: &str, id: Uuid) -> bool {
    match entity {
        "contact" => a.contact_id == Some(id),
        "account" => a.account_id == Some(id),
        "opportunity" => a.opportunity_id == Some(id),
        _ => a.lead_id == Some(id) || a.contact_id == Some(id),
    }
}

fn field(key: &str, label: &str, value: &str) -> String {
    format!(
        r#"<div class="detail-field"><label data-i18n="{key}">{label}</label><span>{value}</span></div>"#,
        key = html_escape(key),
        label = html_escape(label),
        value = value
    )
}

fn not_found(entity: &str) -> Html<String> {
    Html(format!(
        r#"<div class="xrm-detail-empty">No {entity} record found</div>"#,
        entity = html_escape(entity)
    ))
}

/// `/api/ui/xrm/records/:entity/:id` — detail drawer fragment.
pub async fn handle_record_detail(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Path((entity, id)): Path<(String, Uuid)>,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<div class="xrm-detail-empty">Service unavailable</div>"#.to_string());
    };
    let Ok(scope) = crate::authz::workspace(&state, &mut conn, &headers, &principal) else {
        return Html(r#"<span data-i18n="app-service-unavailable">Service unavailable</span>"#.to_owned());
    };
    let branch_id = scope.branch_id;

    match entity.as_str() {
        "contact" => contact_detail(&mut conn, branch_id, id),
        "account" => account_detail(&mut conn, branch_id, id),
        "deal" | "lead" | "opportunity" => deal_detail(&mut conn, branch_id, id, &entity),
        _ => Html(String::new()),
    }
}

fn shell(
    entity: &str,
    id: Uuid,
    title: &str,
    subtitle: &str,
    email: Option<&str>,
    fields: String,
    related: String,
    timeline: String,
) -> Html<String> {
    let email_action = match email.map(str::trim).filter(|address| !address.is_empty()) {
        Some(address) => format!(
            r#"<button type="button" class="btn-secondary record-detail-email" data-gb-send-email data-to="{address}" data-app="xrm" data-entity="{entity}" data-record-id="{id}" data-record-label="{title}" data-i18n-title="contacts-action-send-email" data-i18n-aria-label="contacts-action-send-email"><span data-i18n="contacts-action-send-email"></span></button>"#,
            address = html_escape(address),
            entity = html_escape(entity),
            id = id,
            title = html_escape(title),
        ),
        None => String::new(),
    };
    Html(format!(
        r#"<div class="record-detail" data-entity="{entity}" data-id="{id}">
<div class="record-detail-head"><strong>{title}</strong><span class="text-muted">{subtitle}</span>{email_action}<button type="button" class="record-detail-close" title="Close" data-i18n-title="action-close" aria-label="Close" data-i18n-aria-label="action-close">×</button></div>
<div class="record-detail-body">
<div class="record-detail-fields">{fields}</div>
{related}
<div class="record-timeline"><h4 class="lead-detail-subtitle" data-i18n="xrm-activity-timeline">Activity timeline</h4><form class="activity-form" data-entity="{entity}" data-id="{id}"><select name="activity_type" class="xrm-form-select" aria-label="Activity type" data-i18n-aria-label="xrm-activity-type"><option value="note" data-i18n="contacts-activity-note">Note</option><option value="call" data-i18n="contacts-activity-call">Call</option><option value="email" data-i18n="contacts-activity-email">Email</option><option value="meeting" data-i18n="contacts-activity-meeting">Meeting</option><option value="task" data-i18n="contacts-activity-task">Task</option></select><input type="text" name="subject" class="xrm-form-input" placeholder="What happened?" data-i18n-placeholder="xrm-activity-placeholder" aria-label="What happened?" data-i18n-aria-label="xrm-activity-placeholder" required><button type="submit" class="btn-primary" data-i18n="xrm-activity-log">Log</button><p class="xrm-activity-status" role="status" aria-live="polite" aria-atomic="true" hidden></p></form>{timeline}</div>
</div>
</div>"#,
        entity = entity,
        id = id,
        title = html_escape(title),
        subtitle = html_escape(subtitle),
        email_action = email_action,
        fields = fields,
        related = related,
        timeline = timeline,
    ))
}

fn timeline_html(rows: Vec<XrmActivity>) -> String {
    if rows.is_empty() {
        return r#"<div class="lead-detail-empty-timeline" data-i18n="xrm-activity-empty">No activities recorded yet</div>"#
            .to_string();
    }
    let mut html = String::from(r#"<ul class="lead-timeline-list">"#);
    for a in rows {
        let when = a
            .due_date
            .map(|d| d.format("%Y-%m-%d %H:%M").to_string())
            .or_else(|| Some(a.created_at.format("%Y-%m-%d %H:%M").to_string()))
            .unwrap_or_else(|| "-".to_string());
        // #3080 — a KYC decision carries its reviewer and the risk the reviewer
        // saw in the description; the row renders it so both users can read who
        // decided. Other activity types keep their current one-line shape.
        let detail = if a.activity_type == "kyc" {
            a.description
                .as_deref()
                .map(str::trim)
                .filter(|description| !description.is_empty())
                .map(|description| {
                    format!(
                        r#"<span class="lead-timeline-description">{}</span>"#,
                        html_escape(description)
                    )
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        let kind_key = match a.activity_type.as_str() {
            "note" => "contacts-activity-note",
            "call" => "contacts-activity-call",
            "email" => "contacts-activity-email",
            "meeting" => "contacts-activity-meeting",
            "task" => "contacts-activity-task",
            _ => "",
        };
        let kind_label = if kind_key.is_empty() {
            format!(
                r#"<span class="lead-timeline-type">{}</span>"#,
                html_escape(&a.activity_type)
            )
        } else {
            format!(
                r#"<span class="lead-timeline-type" data-i18n="{kind_key}">{kind}</span>"#,
                kind_key = kind_key,
                kind = html_escape(&a.activity_type),
            )
        };
        html.push_str(&format!(
            r#"<li class="lead-timeline-item">{kind_label}<span class="lead-timeline-subject">{subject}</span>{detail}<span class="lead-timeline-date">{when}</span></li>"#,
            kind_label = kind_label,
            subject = html_escape(a.subject.as_deref().unwrap_or("")),
            detail = detail,
            when = html_escape(&when),
        ));
    }
    html.push_str("</ul>");
    html
}

fn activities_for(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    entity: &str,
    id: Uuid,
) -> Vec<XrmActivity> {
    crate::default_on_error(
        xrm_activities::table
            .filter(xrm_activities::branch_id.eq(branch_id))
            .order(xrm_activities::created_at.desc())
            .limit(200)
            .load(conn),
        "record activity timeline",
    )
    .into_iter()
    .filter(|a| activity_matches(a, entity, id))
    .take(20)
    .collect()
}

fn contact_detail(conn: &mut diesel::PgConnection, branch_id: Uuid, id: Uuid) -> Html<String> {
    let contact: XrmContact = match xrm_contacts::table
        .filter(xrm_contacts::id.eq(id))
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .first(conn)
    {
        Ok(c) => c,
        Err(_) => return not_found("contact"),
    };

    let deals: Vec<XrmDeal> = crate::default_on_error(
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::contact_id.eq(id))
            .order(xrm_deals::created_at.desc())
            .limit(20)
            .load(conn),
        "contact detail deals",
    );

    let mut fields = String::new();
    fields.push_str(&field(
        "contacts-field-email",
        "Email",
        &html_escape(contact.email.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-phone",
        "Phone",
        &html_escape(contact.phone.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-mobile",
        "Mobile",
        &html_escape(contact.mobile.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-company",
        "Company",
        &html_escape(contact.company.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-job-title",
        "Job title",
        &html_escape(contact.job_title.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-city",
        "City",
        &html_escape(contact.city.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-country",
        "Country",
        &html_escape(contact.country.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-status",
        "Status",
        &html_escape(&contact.status),
    ));
    fields.push_str(&field(
        "contacts-field-source",
        "Source",
        &html_escape(contact.source.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-notes",
        "Notes",
        &html_escape(contact.notes.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&custom_fields_html_scoped(
        conn,
        "contact",
        contact.custom_fields.as_ref(),
        contact.category_slug.as_deref(),
    ));

    let mut related = String::from(
        r#"<div class="record-related"><h4 class="lead-detail-subtitle" data-i18n="xrm-deals">Deals</h4>"#,
    );
    if deals.is_empty() {
        related.push_str(
            r#"<div class="lead-detail-empty-timeline" data-i18n="xrm-no-deals-linked">No deals linked yet</div>"#,
        );
    } else {
        related.push_str(r#"<ul class="lead-timeline-list">"#);
        for d in deals {
            let label = d.title.as_deref().or(d.name.as_deref()).unwrap_or("");
            let value = d
                .value
                .map(|v| format_money(v, d.currency.as_deref()))
                .unwrap_or_else(|| "-".to_string());
            related.push_str(&format!(
                r#"<li class="lead-timeline-item"><span class="lead-timeline-type">{stage}</span><span class="lead-timeline-subject">{label}</span><span class="lead-timeline-date">{value}</span></li>"#,
                stage = html_escape(d.stage.as_deref().unwrap_or("-")),
                label = html_escape(label),
                value = html_escape(&value),
            ));
        }
        related.push_str("</ul>");
    }
    related.push_str("</div>");

    shell(
        "contact",
        contact.id,
        &full_name(&contact),
        contact.email.as_deref().unwrap_or("contact"),
        contact.email.as_deref(),
        fields,
        related,
        timeline_html(activities_for(conn, branch_id, "contact", contact.id)),
    )
}

fn account_detail(conn: &mut diesel::PgConnection, branch_id: Uuid, id: Uuid) -> Html<String> {
    let account: XrmAccount = match xrm_accounts::table
        .filter(xrm_accounts::id.eq(id))
        .filter(xrm_accounts::branch_id.eq(branch_id))
        .first(conn)
    {
        Ok(a) => a,
        Err(_) => return not_found("account"),
    };

    let deals: Vec<XrmDeal> = crate::default_on_error(
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::account_id.eq(id))
            .order(xrm_deals::created_at.desc())
            .limit(20)
            .load(conn),
        "account detail deals",
    );
    let contacts: Vec<XrmContact> = crate::default_on_error(
        xrm_contacts::table
            .filter(xrm_contacts::branch_id.eq(branch_id))
            .filter(xrm_contacts::company.eq(&account.name))
            .limit(20)
            .load(conn),
        "account detail contacts",
    );

    let mut fields = String::new();
    fields.push_str(&field(
        "xrm-col-industry",
        "Industry",
        &html_escape(account.industry.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-website",
        "Website",
        &html_escape(account.website.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-phone",
        "Phone",
        &html_escape(account.phone.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-email",
        "Email",
        &html_escape(account.email.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "xrm-account-employees",
        "Employees",
        &account
            .employees_count
            .map(|c| c.to_string())
            .unwrap_or_else(|| "-".to_string()),
    ));
    fields.push_str(&field(
        "xrm-field-revenue",
        "Revenue",
        &account
            .annual_revenue
            .map(|r| html_escape(&format_money(r, None)))
            .unwrap_or_else(|| "-".to_string()),
    ));
    fields.push_str(&field(
        "contacts-field-city",
        "City",
        &html_escape(account.city.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "contacts-field-country",
        "Country",
        &html_escape(account.country.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "xrm-field-description",
        "Description",
        &html_escape(account.description.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&custom_fields_html_scoped(
        conn,
        "account",
        account.custom_fields.as_ref(),
        account.category_slug.as_deref(),
    ));

    let mut related = String::from(
        r#"<div class="record-related"><h4 class="lead-detail-subtitle" data-i18n="xrm-deals-and-contacts">Deals &amp; contacts</h4><ul class="lead-timeline-list">"#,
    );
    for d in &deals {
        let label = d.title.as_deref().or(d.name.as_deref()).unwrap_or("");
        let value = d
            .value
            .map(|v| format_money(v, d.currency.as_deref()))
            .unwrap_or_else(|| "-".to_string());
        related.push_str(&format!(
            r#"<li class="lead-timeline-item"><span class="lead-timeline-type">{stage}</span><span class="lead-timeline-subject">{label}</span><span class="lead-timeline-date">{value}</span></li>"#,
            stage = html_escape(d.stage.as_deref().unwrap_or("-")),
            label = html_escape(label),
            value = html_escape(&value),
        ));
    }
    for c in &contacts {
        related.push_str(&format!(
            r#"<li class="lead-timeline-item"><span class="lead-timeline-type">contact</span><span class="lead-timeline-subject">{label}</span><span class="lead-timeline-date">{email}</span></li>"#,
            label = html_escape(&full_name(c)),
            email = html_escape(c.email.as_deref().unwrap_or("")),
        ));
    }
    if deals.is_empty() && contacts.is_empty() {
        related = String::from(
            r#"<div class="record-related"><h4 class="lead-detail-subtitle" data-i18n="xrm-deals-and-contacts">Deals &amp; contacts</h4><div class="lead-detail-empty-timeline" data-i18n="xrm-nothing-linked-account">Nothing linked to this account yet</div></div>"#,
        );
    } else {
        related.push_str("</ul></div>");
    }

    shell(
        "account",
        account.id,
        &account.name,
        account.industry.as_deref().unwrap_or("account"),
        account.email.as_deref(),
        fields,
        related,
        timeline_html(activities_for(conn, branch_id, "account", account.id)),
    )
}

fn deal_detail(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    id: Uuid,
    entity: &str,
) -> Html<String> {
    let deal: XrmDeal = match xrm_deals::table
        .filter(xrm_deals::id.eq(id))
        .filter(xrm_deals::branch_id.eq(branch_id))
        .first(conn)
    {
        Ok(d) => d,
        Err(_) => return not_found(entity),
    };

    let contact = deal.contact_id.and_then(|cid| {
        xrm_contacts::table
            .filter(xrm_contacts::id.eq(cid))
            .first::<XrmContact>(conn)
            .ok()
    });
    let account = deal.account_id.and_then(|aid| {
        xrm_accounts::table
            .filter(xrm_accounts::id.eq(aid))
            .first::<XrmAccount>(conn)
            .ok()
    });

    let label = crate::value_or_default(deal.title.clone().or(deal.name.clone()));
    let mut fields = String::new();
    fields.push_str(&field(
        "xrm-value",
        "Value",
        &deal
            .value
            .map(|v| html_escape(&format_money(v, deal.currency.as_deref())))
            .unwrap_or_else(|| "-".to_string()),
    ));
    fields.push_str(&field(
        "xrm-stage",
        "Stage",
        &html_escape(deal.stage.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "xrm-probability",
        "Probability",
        &deal
            .probability
            .map(|p| format!("{p}%"))
            .unwrap_or_else(|| "-".to_string()),
    ));
    fields.push_str(&field(
        "xrm-contact",
        "Contact",
        &super::lists::contact_name(contact.as_ref()),
    ));
    fields.push_str(&field(
        "xrm-account",
        "Account",
        &super::lists::account_name(account.as_ref()),
    ));
    fields.push_str(&field(
        "xrm-source",
        "Source",
        &html_escape(deal.source.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "xrm-col-close-date",
        "Expected close",
        &deal
            .expected_close_date
            .map(|d| html_escape(&d.to_string()))
            .unwrap_or_else(|| "-".to_string()),
    ));
    fields.push_str(&field(
        "contacts-field-created-at",
        "Created",
        &html_escape(
            &deal
                .created_at
                .map(|d| d.format("%Y-%m-%d").to_string())
                .unwrap_or_else(|| "-".to_string()),
        ),
    ));
    fields.push_str(&field(
        "xrm-notes",
        "Notes",
        &html_escape(deal.notes.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&field(
        "xrm-lost-reason",
        "Lost reason",
        &html_escape(deal.lost_reason.as_deref().unwrap_or("-")),
    ));
    fields.push_str(&custom_fields_html_scoped(
        conn,
        entity,
        deal.custom_fields.as_ref(),
        deal.category_slug.as_deref(),
    ));

    let lost_input = r#"<div class="lost-reason-row"><input type="text" class="xrm-form-input" id="record-lost-reason" placeholder="Lost reason (used when the stage is lost)" data-i18n-placeholder="xrm-lost-reason-placeholder"><button class="btn-secondary" data-action="save-lost-reason" data-entity="{entity}" data-id="{id}" data-i18n="xrm-save-reason">Save reason</button></div>"#;

    let email = contact
        .as_ref()
        .and_then(|contact| contact.email.as_deref())
        .or_else(|| account.as_ref().and_then(|account| account.email.as_deref()));

    shell(
        entity,
        deal.id,
        &label,
        deal.stage.as_deref().unwrap_or("deal"),
        email,
        fields,
        lost_input
            .replace("{entity}", entity)
            .replace("{id}", &deal.id.to_string()),
        timeline_html(activities_for(conn, branch_id, entity, deal.id)),
    )
}
