use super::history_util::{covers, default_source_url, parse_time, safe_url, Membership};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const SOURCE_ORDER: &[&str] = &["xrm", "tickets", "calendar", "marketing"];

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}

fn pick(object: &Value, names: &[&str]) -> String {
    for name in names {
        let value = text(object.get(*name));
        if !value.is_empty() {
            return value;
        }
    }
    String::new()
}


#[derive(Clone)]
pub struct Event {
    pub key: String,
    pub origin: String,
    pub origin_id: String,
    pub kind: String,
    pub at: Option<i64>,
    pub due_at: Option<i64>,
    pub status: String,
    pub outstanding: bool,
    pub confirmed: bool,
    pub subject: String,
    pub organization_name: String,
    pub role: String,
    pub relation_id: String,
    pub mirror_key: String,
    pub source_url: String,
    pub person_ids: Vec<String>,
    pub mirrors: Vec<String>,
    pub conflict: bool,
    pub cross_source: bool,
    pub role_name: String,
    pub relation_code: String,
    pub mirror_count: usize,
}

pub struct History {
    pub entries: Vec<Event>,
    pub latest: Option<Event>,
    pub next: Option<Event>,
    pub collapsed: usize,
    pub conflicts: usize,
    pub unlinked: usize,
    pub partial: bool,
    pub failed: Vec<String>,
}

fn identity_ids(contact: &Value) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let id = text(contact.get("id"));
    if !id.is_empty() {
        ids.insert(id);
    }
    if let Some(list) = contact.get("duplicateIds").and_then(Value::as_array) {
        for item in list {
            let value = text(Some(item));
            if !value.is_empty() {
                ids.insert(value);
            }
        }
    }
    ids
}

fn memberships_for(contact: &Value) -> Vec<Membership> {
    let mut out = Vec::new();
    let raw_list = contact
        .get("customFields")
        .and_then(|fields| fields.get("memberships"))
        .and_then(Value::as_array);
    if let Some(list) = raw_list {
        for raw in list {
            if raw.get("restricted").and_then(Value::as_bool) == Some(true) {
                continue;
            }
            let visibility = pick(raw, &["visibility"]).to_lowercase();
            if visibility == "hr" || visibility == "private" {
                continue;
            }
            let owner = text(contact.get("id"));
            let id = pick(raw, &["id", "membership_id", "membershipId"]);
            let role = pick(raw, &["role", "title", "job_title", "jobTitle"]);
            let id = if id.is_empty() {
                format!("membership:{owner}:{role}")
            } else {
                id
            };
            out.push(Membership {
                id,
                person_id: pick(raw, &["person_id", "personId", "contact_id", "contactId"]),
                organization_name: pick(
                    raw,
                    &[
                        "organization_name",
                        "organizationName",
                        "account_name",
                        "accountName",
                        "company",
                    ],
                ),
                role,
                valid_from: {
                    let value = pick(raw, &["valid_from", "validFrom", "from", "start"]);
                    parse_time(&value)
                },
                valid_to: {
                    let value = pick(raw, &["valid_to", "validTo", "to", "end"]);
                    parse_time(&value)
                },
            });
        }
    }
    out
}

fn normalize_record(raw_source: &Value, source: &str) -> Option<Event> {
    let raw = if let (Some(event_contact), Some(event)) =
        (raw_source.get("event_contact"), raw_source.get("event"))
    {
        let mut merged = event.clone();
        if let Some(object) = merged.as_object_mut() {
            object.insert("contact_id".to_string(), event_contact.get("contact_id").cloned().unwrap_or(Value::Null));
            object.insert("role".to_string(), event_contact.get("role").cloned().unwrap_or(Value::Null));
            object.insert("response_status".to_string(), event_contact.get("response_status").cloned().unwrap_or(Value::Null));
        }
        merged
    } else {
        raw_source.clone()
    };
    if !raw.is_object() {
        return None;
    }
    let origin = {
        let value = pick(&raw, &["origin", "source_system", "sourceSystem"]);
        if value.is_empty() { source.to_string() } else { value }
    };
    let mut origin_id = pick(&raw, &["origin_id", "originId", "external_id", "externalId", "id"]);
    if source == "marketing" {
        let sequence = raw.get("sequence").map(|v| text(Some(v))).unwrap_or_else(|| "0".to_string());
        origin_id = format!("{origin_id}#{sequence}");
    }
    if origin_id.is_empty() {
        return None;
    }
    let mut ids = Vec::new();
    for name in ["contact_id", "contactId", "person_id", "personId", "requester_id", "requesterId"] {
        let value = text(raw.get(name));
        if !value.is_empty() && !ids.contains(&value) {
            ids.push(value);
        }
    }
    let at_value = pick(&raw, &["at", "occurred_at", "occurredAt", "created_at", "createdAt", "start_time", "startTime"]);
    let at = parse_time(&at_value);
    let mut due_at = parse_time(&pick(&raw, &["due_at", "dueAt", "due_date", "dueDate", "end_time", "endTime"]));
    if due_at.is_none() && source == "calendar" {
        due_at = at;
    }
    let status = pick(&raw, &["status", "response_status", "responseStatus", "state"]).to_lowercase();
    let kind = {
        let value = pick(&raw, &["kind", "activity_type", "activityType", "record_type", "recordType", "type"]);
        if value.is_empty() { source.to_string() } else { value }
    };
    let outstanding_statuses = ["open", "pending", "scheduled", "in_progress", "waiting", "new", "planned"];
    let mut outstanding = outstanding_statuses.contains(&status.as_str());
    let confirmed_statuses = ["completed", "done", "resolved", "closed", "accepted", "attended", "sent", "delivered", "opened", "clicked"];
    let mut confirmed = !outstanding && confirmed_statuses.contains(&status.as_str());
    if raw.get("completed_at").is_some() || raw.get("completedAt").is_some() {
        confirmed = true;
        outstanding = false;
    } else if raw.get("due_date").is_some() || raw.get("dueDate").is_some() {
        outstanding = true;
    }
    let fields = raw.get("custom_fields").cloned().unwrap_or(Value::Null);
    let source_url_raw = pick(&raw, &["source_url", "sourceUrl", "url"]);
    let safe = safe_url(&source_url_raw);
    let source_url = if safe.is_empty() {
        default_source_url(&origin, &origin_id, &ids)
    } else {
        safe
    };
    let organization_name = {
        let explicit = pick(&raw, &["organization_name", "organizationName", "account_name", "accountName"]);
        if explicit.is_empty() {
            pick(&fields, &["organization_name", "organizationName", "account_name", "accountName"])
        } else {
            explicit
        }
    };
    let role = {
        let explicit = pick(&raw, &["role", "job_title", "jobTitle"]);
        if explicit.is_empty() {
            pick(&fields, &["role", "job_title", "jobTitle"])
        } else {
            explicit
        }
    };
    Some(Event {
        key: format!("{origin}/{origin_id}"),
        origin,
        origin_id,
        kind,
        at,
        due_at,
        status,
        outstanding,
        confirmed,
        subject: pick(&raw, &["subject", "title", "name", "ticket_number", "ticketNumber"]),
        organization_name,
        role,
        relation_id: pick(&raw, &["relation_id", "relationId", "membership_id", "membershipId"]),
        mirror_key: pick(&raw, &["mirror_key", "mirrorKey", "canonical_id", "canonicalId"]),
        source_url,
        person_ids: ids,
        mirrors: Vec::new(),
        conflict: false,
        cross_source: false,
        role_name: String::new(),
        relation_code: String::new(),
        mirror_count: 0,
    })
}


fn source_rank(origin: &str) -> usize {
    SOURCE_ORDER
        .iter()
        .position(|item| *item == origin)
        .unwrap_or(SOURCE_ORDER.len())
}

fn same_shape(left: &Event, right: &Event) -> bool {
    left.at == right.at
        && left.status == right.status
        && left.organization_name == right.organization_name
        && left.role == right.role
}

fn describe(mut event: Event, memberships: &[Membership], ids: &BTreeSet<String>) -> Event {
    let relevant: Vec<&Membership> = memberships
        .iter()
        .filter(|m| m.person_id.is_empty() || ids.contains(&m.person_id))
        .collect();
    let (code, active): (&str, Vec<&Membership>) = if !event.relation_id.is_empty() {
        match relevant.iter().copied().find(|m| m.id == event.relation_id) {
            Some(m) if covers(m, event.at) => ("ok", vec![m]),
            _ => ("out-of-range", Vec::new()),
        }
    } else if event.at.is_none() {
        ("undated", Vec::new())
    } else {
        let matching: Vec<&Membership> = relevant
            .into_iter()
            .filter(|m| covers(m, event.at))
            .collect();
        if matching.len() > 1 {
            ("concurrent", matching)
        } else if matching.len() == 1 {
            ("ok", matching)
        } else {
            ("none", Vec::new())
        }
    };
    event.relation_code = code.to_string();
    if code == "concurrent" {
        let roles: Vec<&str> = active.iter().map(|m| m.role.as_str()).filter(|r| !r.is_empty()).collect();
        let orgs: Vec<&str> = active.iter().map(|m| m.organization_name.as_str()).filter(|o| !o.is_empty()).collect();
        event.role_name = roles.join(" + ");
        event.organization_name = orgs.join(" + ");
    } else {
        let membership = active.first();
        event.role_name = if !event.role.is_empty() {
            event.role.clone()
        } else {
            membership.map(|m| m.role.clone()).unwrap_or_default()
        };
        if event.organization_name.is_empty() {
            event.organization_name = membership
                .map(|m| m.organization_name.clone())
                .unwrap_or_default();
        }
    }
    event
}

fn dedupe_events(events: Vec<Event>) -> (Vec<Event>, usize, usize) {
    let mut by_key: BTreeMap<String, Event> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut collapsed = 0usize;
    for event in events {
        let key = event.key.clone();
        if let Some(existing) = by_key.get(&key).cloned() {
            let (mut keep, drop) = if source_rank(&event.origin) < source_rank(&existing.origin) {
                (event, existing)
            } else {
                (existing, event)
            };
            let mut mirrors = keep.mirrors.clone();
            mirrors.extend(drop.mirrors.iter().cloned());
            mirrors.push(drop.key.clone());
            keep.mirrors = mirrors;
            if !same_shape(&keep, &drop) {
                keep.conflict = true;
            }
            keep.outstanding = keep.outstanding || drop.outstanding;
            keep.confirmed = keep.confirmed || drop.confirmed;
            by_key.insert(key, keep);
            collapsed += 1;
        } else {
            order.push(key.clone());
            by_key.insert(key, event);
        }
    }
    let mut by_mirror: BTreeMap<String, Vec<Event>> = BTreeMap::new();
    let mut singles: Vec<Event> = Vec::new();
    for key in &order {
        if let Some(event) = by_key.get(key) {
            if event.mirror_key.is_empty() {
                singles.push(event.clone());
            } else {
                by_mirror.entry(event.mirror_key.clone()).or_default().push(event.clone());
            }
        }
    }
    let mut conflicts = 0usize;
    for (_, mut group) in by_mirror {
        group.sort_by(|a, b| source_rank(&a.origin).cmp(&source_rank(&b.origin)));
        if group.is_empty() {
            continue;
        }
        let keep = group[0].clone();
        let rest = group[1..].to_vec();
        collapsed += rest.len();
        let mut merged = keep;
        if rest.iter().any(|event| !same_shape(&merged, event)) {
            merged.conflict = true;
            conflicts += 1;
        }
        let mut mirrors = merged.mirrors.clone();
        for event in &rest {
            mirrors.push(event.key.clone());
        }
        merged.mirrors = mirrors;
        merged.cross_source = true;
        let origins: BTreeSet<&str> = group.iter().map(|event| event.origin.as_str()).collect();
        merged.mirror_count = origins.len();
        merged.outstanding = group.iter().any(|event| event.outstanding);
        merged.confirmed = group.iter().any(|event| event.confirmed);
        singles.push(merged);
    }
    (singles, collapsed, conflicts)
}

pub fn build_history(contact: &Value, records: &Value, errors: &Value) -> History {
    let ids = identity_ids(contact);
    let memberships = memberships_for(contact);
    let mut raw_events = Vec::new();
    let mut unlinked = 0usize;
    let mut failed = Vec::new();
    let mut partial = false;
    for source in SOURCE_ORDER {
        if errors.get(*source).map(|v| !v.is_null()).unwrap_or(false) {
            partial = true;
            failed.push((*source).to_string());
        }
        if let Some(list) = records.get(*source).and_then(Value::as_array) {
            for raw in list {
                if let Some(event) = normalize_record(raw, *source) {
                    if event.person_ids.iter().any(|id| ids.contains(id)) {
                        raw_events.push(event);
                    } else {
                        unlinked += 1;
                    }
                }
            }
        }
    }
    let (items, collapsed, conflicts) = dedupe_events(raw_events);
    let mut entries: Vec<Event> = items
        .into_iter()
        .map(|event| describe(event, &memberships, &ids))
        .collect();
    entries.sort_by(|left, right| match (left.at, right.at) {
        (None, None) => left.key.cmp(&right.key),
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(a), Some(b)) => a.cmp(&b),
    });
    let latest = entries
        .iter()
        .filter(|entry| entry.at.is_some() && entry.confirmed)
        .last()
        .cloned();
    let mut open: Vec<Event> = entries
        .iter()
        .filter(|entry| entry.outstanding)
        .cloned()
        .collect();
    open.sort_by(|left, right| {
        let a = left.due_at.or(left.at);
        let b = right.due_at.or(right.at);
        match (a, b) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            (Some(x), Some(y)) => x.cmp(&y),
        }
    });
    History {
        entries,
        latest,
        next: open.first().cloned(),
        collapsed,
        conflicts,
        unlinked,
        partial,
        failed,
    }
}


