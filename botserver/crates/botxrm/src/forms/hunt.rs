//! Deterministic hunt: classify a page, harvest only publicly published
//! contact details and propose a programme form + contact + follow-up task.
//! Dry-run writes nothing; apply is explicit (`confirm=true`).

use std::collections::BTreeMap;

use diesel::prelude::*;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::schema::{xrm_contacts, xrm_programme_forms};

use super::classify;
use super::harvest_runs::{self, HarvestRunInput};
use super::tasks::{self, TaskInput};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HarvestedEmail {
    pub email: String,
    pub role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedForm {
    pub name: String,
    pub funder: String,
    pub url: String,
    pub lane: String,
    pub form_vendor: String,
    pub status: String,
    pub criteria: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedContact {
    pub email: Option<String>,
    pub role: String,
    pub socials: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedTask {
    pub task_key: String,
    pub task_type: String,
    pub title: String,
    pub lane: String,
    pub priority: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HuntProposal {
    pub url: String,
    pub title: String,
    pub kind: String,
    pub vendor: String,
    pub lane: String,
    pub fingerprint: String,
    pub signals: Vec<String>,
    pub emails: Vec<HarvestedEmail>,
    pub socials: BTreeMap<String, Vec<String>>,
    pub programme_form: ProposedForm,
    pub contact: Option<ProposedContact>,
    pub task: ProposedTask,
}

#[derive(Debug, Clone)]
pub struct HuntApplyResult {
    pub run_id: Uuid,
    pub programme_form_id: Uuid,
    pub contact_id: Option<Uuid>,
    pub task_id: Uuid,
    pub evidence: serde_json::Value,
}

/// Lanes a reviewed harvest may be routed to. `auto` is resolved by the client
/// to one of these values before apply, so it is never a stored lane.
pub const LANES: &[&str] = &[
    "capital",
    "grant",
    "credit",
    "programme",
    "perk",
    "media",
    "distribution",
    "lead",
];

/// Accepts a known lane and returns its storage spelling. Unknown or empty
/// values are rejected so an API caller cannot persist a lane the queue,
/// priority table and review UI do not understand.
pub fn normalize_lane(raw: &str) -> Option<&'static str> {
    let value = raw.trim().to_ascii_lowercase();
    LANES
        .iter()
        .copied()
        .find(|lane| *lane == value.as_str())
}

fn host_of(url: &str) -> String {
    let without_scheme = url.split("://").nth(1).unwrap_or(url);
    without_scheme.split('/').next().unwrap_or(url).to_string()
}

/// Stable idempotency key for a harvest source.
///
/// The task key used to include the raw page fingerprint, so a rotating page
/// nonce produced a new key and a repeated reviewed save queued duplicate
/// follow-up tasks. The source URL is the stable identity: normalize the
/// fragment and hash it, keeping the key short and independent of page HTML.
pub fn task_key_for(url: &str) -> String {
    let canonical = url.trim().split('#').next().unwrap_or(url);
    let digest = Sha256::digest(canonical.as_bytes());
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("form:{hex}")
}

pub(super) fn page_title(html: &str, url: &str) -> String {
    let document = Html::parse_document(html);
    if let Ok(selector) = Selector::parse("title") {
        if let Some(title) = document.select(&selector).next() {
            let text = title
                .text()
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !text.is_empty() {
                return text;
            }
        }
    }
    host_of(url)
}

/// Infer a lane from page text. It never upgrades a perk to capital by accident.
pub fn infer_lane(text: &str) -> String {
    let lowered = text.to_ascii_lowercase();
    let rules: &[(&str, &str)] = &[
        ("grant", "grant,edital,foundation,fomento"),
        ("capital", "venture,angel,investor,vc fund,syndicate"),
        ("credit", "credit,crédito,cloud credits,tax credit"),
        ("programme", "accelerator,incubator,fellowship,aceleradora"),
        ("perk", "discount,perk,membership"),
    ];
    for (lane, needles) in rules {
        if needles.split(',').any(|needle| lowered.contains(needle)) {
            return (*lane).to_string();
        }
    }
    "programme".to_string()
}

pub fn lane_priority(lane: &str) -> i32 {
    match lane {
        "capital" => 10,
        "grant" => 20,
        "credit" => 30,
        "programme" => 40,
        "perk" => 50,
        "media" => 60,
        "distribution" => 70,
        "lead" => 80,
        _ => 90,
    }
}

/// Pure analysis used by dry-run and apply.
pub fn analyze(url: &str, html: &str) -> HuntProposal {
    let title = page_title(html, url);
    let kind = classify::page_kind(html, url).to_string();
    let vendor = classify::vendor(html, url);
    let lane = infer_lane(&format!("{title} {url}"));
    let fingerprint = classify::page_fingerprint(html);
    let raw_emails = classify::harvest_emails(html);
    let socials = classify::harvest_socials(html);
    let emails: Vec<HarvestedEmail> = raw_emails
        .into_iter()
        .map(|email| {
            let role = classify::classify_role(&email, &title);
            HarvestedEmail { email, role }
        })
        .collect();
    let primary_role = emails
        .first()
        .map(|item| item.role.clone())
        .unwrap_or_else(|| "general".to_string());

    let programme_form = ProposedForm {
        name: title.clone(),
        funder: host_of(url),
        url: url.to_string(),
        lane: lane.clone(),
        form_vendor: vendor.clone(),
        status: if kind == "has_form" {
            "qualified".to_string()
        } else {
            "discovered".to_string()
        },
        criteria: serde_json::json!({}),
    };
    let contact = emails.first().map(|item| ProposedContact {
        email: Some(item.email.clone()),
        role: item.role.clone(),
        socials: socials.clone(),
    });
    let contact = contact.or_else(|| {
        if socials.is_empty() {
            None
        } else {
            Some(ProposedContact {
                email: None,
                role: primary_role,
                socials: socials.clone(),
            })
        }
    });
    let task = ProposedTask {
        task_key: task_key_for(url),
        task_type: "form".to_string(),
        title: format!("Apply: {title}"),
        lane: lane.clone(),
        priority: lane_priority(&lane),
    };

    HuntProposal {
        url: url.to_string(),
        title,
        kind,
        vendor: vendor.clone(),
        lane,
        fingerprint,
        signals: vec![
            format!("kind:{}", classify::page_kind(html, url)),
            format!("vendor:{vendor}"),
        ],
        emails,
        socials,
        programme_form,
        contact,
        task,
    }
}

fn upsert_programme_form(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    proposal: &HuntProposal,
) -> QueryResult<Uuid> {
    let now = chrono::Utc::now();
    let form = &proposal.programme_form;
    let row = (
        xrm_programme_forms::id.eq(Uuid::new_v4()),
        xrm_programme_forms::org_id.eq(org_id),
        xrm_programme_forms::branch_id.eq(branch_id),
        xrm_programme_forms::name.eq(form.name.clone()),
        xrm_programme_forms::funder.eq(Some(form.funder.clone())),
        xrm_programme_forms::url.eq(form.url.clone()),
        xrm_programme_forms::lane.eq(Some(form.lane.clone())),
        xrm_programme_forms::form_vendor.eq(Some(form.form_vendor.clone())),
        xrm_programme_forms::criteria.eq(form.criteria.clone()),
        xrm_programme_forms::status.eq(form.status.clone()),
        xrm_programme_forms::discovered_at.eq(now),
        xrm_programme_forms::metadata.eq(serde_json::json!({"source": "hunt"})),
    );
    diesel::insert_into(xrm_programme_forms::table)
        .values(row)
        .on_conflict((
            xrm_programme_forms::org_id,
            xrm_programme_forms::branch_id,
            xrm_programme_forms::url,
        ))
        .do_update()
        .set((
            xrm_programme_forms::name.eq(form.name.clone()),
            xrm_programme_forms::funder.eq(Some(form.funder.clone())),
            xrm_programme_forms::lane.eq(Some(form.lane.clone())),
            xrm_programme_forms::form_vendor.eq(Some(form.form_vendor.clone())),
        ))
        .execute(conn)?;
    xrm_programme_forms::table
        .filter(xrm_programme_forms::org_id.eq(org_id))
        .filter(xrm_programme_forms::branch_id.eq(branch_id))
        .filter(xrm_programme_forms::url.eq(&form.url))
        .select(xrm_programme_forms::id)
        .first(conn)
}

fn save_contact(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    proposal: &HuntProposal,
) -> QueryResult<Option<Uuid>> {
    let Some(email) = proposal.emails.first().map(|item| item.email.clone()) else {
        return Ok(None);
    };
    let existing = xrm_contacts::table
        .filter(xrm_contacts::org_id.eq(org_id))
        .filter(xrm_contacts::branch_id.eq(branch_id))
        .filter(xrm_contacts::email.eq(Some(email.clone())))
        .select(xrm_contacts::id)
        .first::<Uuid>(conn)
        .optional()?;
    if let Some(id) = existing {
        return Ok(Some(id));
    }
    let now = chrono::Utc::now();
    let id = Uuid::new_v4();
    let first_name = email.split('@').next().unwrap_or(&email).to_string();
    diesel::insert_into(xrm_contacts::table)
        .values((
            xrm_contacts::id.eq(id),
            xrm_contacts::org_id.eq(org_id),
            xrm_contacts::bot_id.eq(bot_id),
            xrm_contacts::branch_id.eq(branch_id),
            xrm_contacts::first_name.eq(Some(first_name)),
            xrm_contacts::email.eq(Some(email.clone())),
            xrm_contacts::source.eq(Some("xrm_hunt".to_string())),
            xrm_contacts::status.eq("active"),
            xrm_contacts::created_at.eq(now),
            xrm_contacts::updated_at.eq(now),
        ))
        .execute(conn)?;
    Ok(Some(id))
}

/// Explicit write path. The caller must pass `confirm=true` and the reviewed
/// proposal first. The run row makes the applied result verifiable later.
pub fn apply(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    proposal: &HuntProposal,
    actor: Option<&str>,
) -> QueryResult<HuntApplyResult> {
    let run_id = Uuid::new_v4();
    let programme_form_id = upsert_programme_form(conn, org_id, branch_id, proposal)?;
    let contact_id = save_contact(conn, org_id, branch_id, bot_id, proposal)?;
    if let Some(contact_id) = contact_id {
        diesel::update(
            xrm_programme_forms::table
                .filter(xrm_programme_forms::id.eq(programme_form_id))
                .filter(xrm_programme_forms::branch_id.eq(branch_id)),
        )
        .set(xrm_programme_forms::contact_id.eq(Some(contact_id)))
        .execute(conn)?;
    }

    let mut task_input = TaskInput::new(
        proposal.task.task_key.clone(),
        proposal.task.task_type.as_str(),
        proposal.task.title.clone(),
    );
    task_input.lane = Some(proposal.task.lane.clone());
    task_input.priority = proposal.task.priority;
    task_input.form_id = Some(programme_form_id);
    task_input.status = "open".to_string();
    task_input.payload = serde_json::json!({
        "url": proposal.url.clone(),
        "vendor": proposal.vendor.clone(),
        "fingerprint": proposal.fingerprint.clone(),
        "programme_form_id": programme_form_id,
        "run_id": run_id,
    });
    let task = tasks::create(conn, org_id, branch_id, task_input)?;
    let evidence = serde_json::json!({
        "run_id": run_id,
        "url": proposal.url,
        "kind": proposal.kind,
        "vendor": proposal.vendor,
        "lane": proposal.lane,
        "emails": proposal.emails.iter().map(|item| item.email.clone()).collect::<Vec<_>>(),
        "socials": proposal.socials,
        "programme_form_id": programme_form_id,
        "contact_id": contact_id,
        "task_id": task.id,
    });
    diesel::update(
        crate::schema::xrm_tasks::table
            .filter(crate::schema::xrm_tasks::id.eq(task.id))
            .filter(crate::schema::xrm_tasks::org_id.eq(org_id))
            .filter(crate::schema::xrm_tasks::branch_id.eq(branch_id)),
    )
    .set(crate::schema::xrm_tasks::evidence.eq(evidence.clone()))
    .execute(conn)?;

    let proposal_json = serde_json::to_value(proposal)
        .map_err(|error| diesel::result::Error::SerializationError(Box::new(error)))?;
    harvest_runs::record(
        conn,
        org_id,
        branch_id,
        HarvestRunInput {
            id: run_id,
            url: &proposal.url,
            lane: &proposal.lane,
            fingerprint: &proposal.fingerprint,
            proposal: &proposal_json,
            evidence: &evidence,
            programme_form_id,
            contact_id,
            task_id: task.id,
            actor,
        },
    )?;

    Ok(HuntApplyResult {
        run_id,
        programme_form_id,
        contact_id,
        task_id: task.id,
        evidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_key_is_stable_when_the_page_nonce_changes() {
        let first = analyze("https://example.org/grants", "<title>A</title><p>one</p>");
        let second = analyze("https://example.org/grants", "<title>A</title><p>two</p>");
        assert_ne!(first.fingerprint, second.fingerprint);
        assert_eq!(first.task.task_key, second.task.task_key);
        assert_eq!(
            first.task.task_key,
            task_key_for("https://example.org/grants#apply")
        );
    }

    #[test]
    fn only_review_lanes_are_accepted() {
        assert_eq!(normalize_lane(" Grant "), Some("grant"));
        assert_eq!(normalize_lane("capital"), Some("capital"));
        assert_eq!(normalize_lane("auto"), None);
        assert_eq!(normalize_lane("other:branch"), None);
        assert_eq!(normalize_lane(""), None);
    }
}
