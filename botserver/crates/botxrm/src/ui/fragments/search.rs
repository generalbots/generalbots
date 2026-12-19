//! #1441 — global XRM search across deals, contacts and accounts, plus the
//! `<option>` lists the create/edit forms use for their relationship pickers.

use axum::{extract::{Query, State}, http::HeaderMap, response::Html};
use diesel::prelude::*;
use std::sync::Arc;

use super::lists::full_name;
use super::{format_money, TermQuery};
use crate::models::{html_escape, XrmDeal};
use crate::schema::{xrm_accounts, xrm_contacts, xrm_deals};
use crate::CrateState;

/// `/api/xrm/search?q=` — the header dropdown: deals, contacts and accounts.
pub async fn handle_xrm_search(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<TermQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<div class="search-empty"><p>Search unavailable</p></div>"#.to_string());
    };
    let Ok(scope) = crate::authz::workspace(&state, &mut conn, &headers, &principal) else {
        return Html(r#"<span data-i18n="app-service-unavailable">Service unavailable</span>"#.to_owned());
    };
    let branch_id = scope.branch_id;
    let q = crate::value_or_default(query.q).trim().to_lowercase();
    if q.is_empty() {
        return Html(
            r#"<div class="search-empty"><p>Type to search deals, contacts and accounts</p></div>"#
                .to_string(),
        );
    }
    let term = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    let pattern = format!("%{term}%");

    let deals: Vec<XrmDeal> = crate::default_on_error(
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::title.ilike(&pattern).or(xrm_deals::name.ilike(&pattern)))
            .order(xrm_deals::updated_at.desc())
            .limit(8)
            .load(&mut conn),
        "search deals",
    );

    let contacts: Vec<crate::models::XrmContact> = crate::default_on_error(
        xrm_contacts::table
            .filter(xrm_contacts::branch_id.eq(branch_id))
            .filter(
                xrm_contacts::first_name
                    .ilike(&pattern)
                    .or(xrm_contacts::last_name.ilike(&pattern))
                    .or(xrm_contacts::email.ilike(&pattern)),
            )
            .order(xrm_contacts::updated_at.desc())
            .limit(8)
            .load(&mut conn),
        "search contacts",
    );

    let accounts: Vec<crate::models::XrmAccount> = crate::default_on_error(
        xrm_accounts::table
            .filter(xrm_accounts::branch_id.eq(branch_id))
            .filter(xrm_accounts::name.ilike(&pattern))
            .order(xrm_accounts::updated_at.desc())
            .limit(8)
            .load(&mut conn),
        "search accounts",
    );

    if deals.is_empty() && contacts.is_empty() && accounts.is_empty() {
        let q = html_escape(&q);
        return Html(format!(
            r#"<div class="search-empty"><p>No results for "{q}"</p></div>"#
        ));
    }

    let mut html = String::new();
    if !deals.is_empty() {
        html.push_str(r#"<div class="search-group"><div class="search-group-title">Deals</div>"#);
        for deal in deals {
            let title = deal.title.as_deref().or(deal.name.as_deref()).unwrap_or("");
            let meta = crate::value_or_default(
                deal.value.map(|v| format_money(v, deal.currency.as_deref())),
            );
            html.push_str(&result_link("lead", deal.id, title, &meta));
        }
        html.push_str("</div>");
    }
    if !contacts.is_empty() {
        html.push_str(r#"<div class="search-group"><div class="search-group-title">Contacts</div>"#);
        for contact in contacts {
            html.push_str(&result_link(
                "contact",
                contact.id,
                &full_name(&contact),
                contact.email.as_deref().unwrap_or(""),
            ));
        }
        html.push_str("</div>");
    }
    if !accounts.is_empty() {
        html.push_str(r#"<div class="search-group"><div class="search-group-title">Accounts</div>"#);
        for account in accounts {
            html.push_str(&result_link(
                "account",
                account.id,
                &account.name,
                account.industry.as_deref().unwrap_or(""),
            ));
        }
        html.push_str("</div>");
    }
    Html(html)
}

/// Search hits open the record drawer in-place (no full navigation) so the
/// user keeps their grid state.
fn result_link(entity: &str, id: uuid::Uuid, name: &str, meta: &str) -> String {
    format!(
        r##"<a class="search-result" href="#" data-action="view" data-entity="{entity}" data-id="{id}"><span class="search-result-name">{label}</span><span class="search-result-meta">{detail}</span></a>"##,
        entity = entity,
        id = id,
        label = html_escape(name),
        detail = html_escape(meta),
    )
}

/// `/api/xrm/accounts/search?q=` — account `<option>` list for form selects.
pub async fn handle_xrm_accounts_search(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<TermQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<option value="">No accounts</option>"#.to_string());
    };
    let Ok(scope) = crate::authz::workspace(&state, &mut conn, &headers, &principal) else {
        return Html(r#"<span data-i18n="app-service-unavailable">Service unavailable</span>"#.to_owned());
    };
    let branch_id = scope.branch_id;

    let mut accounts: Vec<crate::models::XrmAccount> = crate::default_on_error(
        xrm_accounts::table
            .filter(xrm_accounts::branch_id.eq(branch_id))
            .order(xrm_accounts::name)
            .limit(200)
            .load(&mut conn),
        "account picker lookup",
    );

    if let Some(term) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let needle = term.to_lowercase();
        accounts.retain(|a| a.name.to_lowercase().contains(&needle));
    }
    if accounts.is_empty() {
        return Html(r#"<option value="">No accounts available</option>"#.to_string());
    }

    let mut html = String::new();
    for account in accounts {
        html.push_str(&format!(
            r#"<option value="{id}">{name}</option>"#,
            id = account.id,
            name = html_escape(&account.name)
        ));
    }
    Html(html)
}

/// `/api/xrm/contacts/search?q=` — contact `<option>` list for form selects.
pub async fn handle_xrm_contacts_search(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<TermQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<option value="">No contacts</option>"#.to_string());
    };
    let Ok(scope) = crate::authz::workspace(&state, &mut conn, &headers, &principal) else {
        return Html(r#"<span data-i18n="app-service-unavailable">Service unavailable</span>"#.to_owned());
    };
    let branch_id = scope.branch_id;

    let mut contacts: Vec<crate::models::XrmContact> = crate::default_on_error(
        xrm_contacts::table
            .filter(xrm_contacts::branch_id.eq(branch_id))
            .order(xrm_contacts::created_at.desc())
            .limit(200)
            .load(&mut conn),
        "contact picker lookup",
    );

    if let Some(term) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let needle = term.to_lowercase();
        contacts.retain(|c| {
            [full_name(c), crate::value_or_default(c.email.clone())]
                .iter()
                .any(|v| v.to_lowercase().contains(&needle))
        });
    }
    if contacts.is_empty() {
        return Html(r#"<option value="">No contacts available</option>"#.to_string());
    }

    let mut html = String::new();
    for contact in contacts {
        let label = format!(
            "{} · {}",
            full_name(&contact),
            crate::value_or_default(contact.email.clone())
        );
        html.push_str(&format!(
            r#"<option value="{id}">{label}</option>"#,
            id = contact.id,
            label = html_escape(&label)
        ));
    }
    Html(html)
}

/// `/api/xrm/opportunities/search?q=` — open-opportunity `<option>` list.
pub async fn handle_xrm_opportunities_search(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    principal: crate::authz::Principal,
    Query(query): Query<TermQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.db_pool.get() else {
        return Html(r#"<option value="">No opportunities</option>"#.to_string());
    };
    let Ok(scope) = crate::authz::workspace(&state, &mut conn, &headers, &principal) else {
        return Html(r#"<span data-i18n="app-service-unavailable">Service unavailable</span>"#.to_owned());
    };
    let branch_id = scope.branch_id;

    let mut opportunities: Vec<XrmDeal> = crate::default_on_error(
        xrm_deals::table
            .filter(xrm_deals::branch_id.eq(branch_id))
            .filter(xrm_deals::lead_id.is_not_null())
            .order(xrm_deals::created_at.desc())
            .limit(200)
            .load(&mut conn),
        "opportunity picker lookup",
    );

    if let Some(term) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let needle = term.to_lowercase();
        opportunities.retain(|o| {
            [o.title.as_deref().unwrap_or(""), o.name.as_deref().unwrap_or("")]
                .iter()
                .any(|v| v.to_lowercase().contains(&needle))
        });
    }
    if opportunities.is_empty() {
        return Html(r#"<option value="">No open opportunities</option>"#.to_string());
    }

    let mut html = String::new();
    for opp in opportunities {
        let label = opp.title.as_deref().or(opp.name.as_deref()).unwrap_or("");
        html.push_str(&format!(
            r#"<option value="{id}">{label}</option>"#,
            id = opp.id,
            label = html_escape(label)
        ));
    }
    Html(html)
}
