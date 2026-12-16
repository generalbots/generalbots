//! Rust port of the People relationship-history engine (#4114).

use crate::common::{iso_day, parse_iso_ms};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const SOURCE_ORDER: [&str; 4] = ["xrm", "tickets", "calendar", "marketing"];
const OUTSTANDING: [&str; 7] = ["open", "pending", "scheduled", "in_progress", "waiting", "new", "planned"];
const CONFIRMED: [&str; 10] = [
    "completed", "done", "resolved", "closed", "accepted", "attended", "sent", "delivered",
    "opened", "clicked",
];

#[derive(Clone, Debug, Default)]
pub struct Membership {
    pub id: String,
    pub person_id: String,
    pub organization_name: String,
    pub role: String,
    pub valid_from: Option<i64>,
    pub valid_to: Option<i64>,
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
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
    pub description: String,
    pub organization_id: String,
    pub organization_name: String,
    pub role: String,
    pub relation_id: String,
    pub mirror_key: String,
    pub source_url: String,
    pub person_ids: Vec<String>,
    pub relation_code: String,
    pub role_name: String,
    pub mirrors: Vec<String>,
    pub conflict: bool,
    pub cross_source: bool,
    pub mirror_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct SourceInfo {
    pub id: String,
    pub count: usize,
    pub error: String,
}

#[derive(Clone, Debug, Default)]
pub struct History {
    pub contact_id: String,
    pub entries: Vec<Entry>,
    pub latest: Option<Entry>,
    pub next: Option<Entry>,
    pub organizations: Vec<String>,
    pub sources: Vec<SourceInfo>,
    pub memberships: Vec<Membership>,
    pub collapsed: usize,
    pub conflicts: usize,
    pub unlinked: usize,
    pub partial: bool,
    pub failed: Vec<String>,
}

fn text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn get_text(object: &Value, names: &[&str]) -> String {
    for name in names {
        let value = text(object.get(*name));
        if !value.is_empty() {
            return value;
        }
    }
    String::new()
}

fn time_value(value: Option<&Value>) -> Option<i64> {
    match value {
        Some(Value::String(text)) if !text.trim().is_empty() => parse_iso_ms(text.trim()),
        Some(Value::Number(number)) => number.as_i64().map(|value| if value < 1_000_000_000_000 { value * 1000 } else { value }),
        _ => None,
    }
}

fn time_field(object: &Value, names: &[&str]) -> Option<i64> {
    for name in names {
        if let Some(value) = object.get(*name) {
            if let Some(parsed) = time_value(Some(value)) {
                return Some(parsed);
            }
            let raw = text(Some(value));
            if !raw.is_empty() {
                if let Some(parsed) = parse_iso_ms(&raw) {
                    return Some(parsed);
                }
            }
        }
    }
    None
}

pub fn identity_set(contact: &Value) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let mut add = |value: String| {
        let cleaned = value.trim().to_string();
        if !cleaned.is_empty() {
            ids.insert(cleaned);
        }
    };
    add(get_text(contact, &["id"]));
    for key in ["duplicateIds", "identity_ids", "identityIds"] {
        if let Some(Value::Array(items)) = contact.get(key) {
            for item in items {
                add(text(Some(item)));
            }
        }
    }
    for key in ["source_identities", "sourceIdentities"] {
        if let Some(Value::Array(items)) = contact.get(key) {
            for item in items {
                for name in ["id", "contact_id", "contactId"] {
                    add(get_text(item, &[name]));
                }
            }
        }
    }
    ids
}

fn membership_list(contact: &Value) -> Vec<Value> {
    let fields = match contact.get("customFields").or_else(|| contact.get("custom_fields")) {
        Some(Value::Object(fields)) => Value::Object(fields.clone()),
        _ => Value::Object(serde_json::Map::new()),
    };
    for list in [
        contact.get("memberships"),
        contact.get("relationship_history"),
        contact.get("relationshipHistory"),
        fields.get("memberships"),
        fields.get("relationship_history"),
        fields.get("relationshipHistory"),
        fields.get("roles"),
        fields.get("role_history"),
    ] {
        if let Some(Value::Array(items)) = list {
            return items.clone();
        }
    }
    Vec::new()
}

pub fn contact_memberships(contact: &Value) -> Vec<Membership> {
    let owner = get_text(contact, &["id"]);
    let mut out = Vec::new();
    for raw in membership_list(contact) {
        if raw.get("restricted").and_then(Value::as_bool) == Some(true)
            || raw.get("is_restricted").and_then(Value::as_bool) == Some(true)
        {
            continue;
        }
        let visibility = get_text(&raw, &["visibility"]).to_lowercase();
        if visibility == "hr" || visibility == "private" {
            continue;
        }
        let mut id = get_text(&raw, &["id", "membership_id", "membershipId"]);
        if id.is_empty() {
            id = format!("membership:{owner}:{}", get_text(&raw, &["role", "title"]));
        }
        out.push(Membership {
            id,
            person_id: get_text(&raw, &["person_id", "personId", "contact_id", "contactId"]),
            organization_name: get_text(
                &raw,
                &["organization_name", "organizationName", "account_name", "accountName", "company"],
            ),
            role: get_text(&raw, &["role", "title", "job_title", "jobTitle"]),
            valid_from: time_field(&raw, &["valid_from", "validFrom", "from", "start"]),
            valid_to: time_field(&raw, &["valid_to", "validTo", "to", "end"]),
        });
    }
    out
}

fn covers(membership: &Membership, at: Option<i64>) -> bool {
    let Some(at) = at else {
        return true;
    };
    if membership.valid_from.map(|value| value > at).unwrap_or(false) {
        return false;
    }
    if membership.valid_to.map(|value| value < at).unwrap_or(false) {
        return false;
    }
    true
}

fn unwrap(raw: &Value, source: &str) -> Value {
    if raw.get("event_contact").is_some() && raw.get("event").is_some() {
        let mut event = match raw.get("event") {
            Some(Value::Object(map)) => map.clone(),
            _ => serde_json::Map::new(),
        };
        if let Some(contact) = raw.get("event_contact") {
            for key in ["contact_id", "role", "response_status"] {
                if let Some(value) = contact.get(key) {
                    event.insert(key.to_string(), value.clone());
                }
            }
        }
        return Value::Object(event);
    }
    if source == "calendar" && raw.get("event").is_some() && raw.get("start_time").is_none() {
        let mut event = match raw.get("event") {
            Some(Value::Object(map)) => map.clone(),
            _ => serde_json::Map::new(),
        };
        event.insert(
            "contact_id".to_string(),
            Value::String(get_text(raw, &["contact_id", "contactId"])),
        );
        return Value::Object(event);
    }
    raw.clone()
}

fn person_ids(raw: &Value) -> Vec<String> {
    let mut ids = Vec::new();
    let mut add = |value: String| {
        let cleaned = value.trim().to_string();
        if !cleaned.is_empty() && !ids.contains(&cleaned) {
            ids.push(cleaned);
        }
    };
    for name in ["contact_id", "contactId", "person_id", "personId", "requester_id", "requesterId"] {
        add(get_text(raw, &[name]));
    }
    for key in ["person_ids", "personIds"] {
        if let Some(Value::Array(items)) = raw.get(key) {
            for item in items {
                add(text(Some(item)));
            }
        }
    }
    for key in ["attendees", "recipients"] {
        if let Some(Value::Array(items)) = raw.get(key) {
            for item in items {
                for name in ["contact_id", "contactId", "person_id"] {
                    add(get_text(item, &[name]));
                }
            }
        }
    }
    ids
}

fn safe_url(value: &str) -> String {
    let url = value.trim();
    let lower = url.to_lowercase();
    let allowed = lower.starts_with("http://")
        || lower.starts_with("https://")
        || (url.starts_with('/') && !url.starts_with("//"))
        || url.starts_with('#');
    if allowed {
        url.to_string()
    } else {
        String::new()
    }
}

fn encode_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let allowed = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if allowed {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn default_source_url(origin: &str, origin_id: &str, ids: &[String]) -> String {
    if origin == "tickets" {
        return format!("/#tickets?ticket={}", encode_component(origin_id));
    }
    if origin == "calendar" {
        return format!("/#calendar?event={}", encode_component(origin_id));
    }
    if let Some(person) = ids.first() {
        return format!(
            "/#xrm/contacts/{}?activity={}",
            encode_component(person),
            encode_component(origin_id)
        );
    }
    String::new()
}

pub fn normalize_record(raw_source: &Value, source: &str) -> Option<Entry> {
    let raw = unwrap(raw_source, source);
    if !raw.is_object() {
        return None;
    }
    let origin = {
        let value = get_text(&raw, &["origin", "source_system", "sourceSystem"]);
        if value.is_empty() {
            source.to_string()
        } else {
            value
        }
    };
    let mut origin_id = get_text(&raw, &["origin_id", "originId", "external_id", "externalId", "id"]);
    if source == "marketing" {
        let sequence = match raw.get("sequence") {
            None | Some(Value::Null) => "0".to_string(),
            Some(value) => text(Some(value)),
        };
        origin_id = format!("{origin_id}#{sequence}");
    }
    if origin_id.is_empty() {
        return None;
    }
    let ids = person_ids(&raw);
    let at = time_field(
        &raw,
        &["at", "occurred_at", "occurredAt", "created_at", "createdAt", "start_time", "startTime"],
    );
    let mut due_at = time_field(
        &raw,
        &["due_at", "dueAt", "due_date", "dueDate", "end_time", "endTime"],
    );
    if due_at.is_none() && source == "calendar" {
        due_at = at;
    }
    let status = get_text(&raw, &["status", "response_status", "responseStatus", "state"]).to_lowercase();
    let kind = {
        let value = get_text(
            &raw,
            &["kind", "activity_type", "activityType", "record_type", "recordType", "type"],
        );
        if value.is_empty() {
            source.to_string()
        } else {
            value
        }
    };
    let fields = raw.get("custom_fields").or_else(|| raw.get("customFields"));
    let empty_fields = Value::Object(serde_json::Map::new());
    let fields_ref = fields.unwrap_or(&empty_fields);
    let now = common::utc_ms(2026, 12, 16, 0);
    let future = at.map(|value| value > now).unwrap_or(false);
    let mut outstanding = raw.get("outstanding").and_then(Value::as_bool) == Some(true)
        || OUTSTANDING.contains(&status.as_str())
        || (source == "calendar" && future && status != "cancelled" && status != "declined");
    let mut confirmed = raw.get("confirmed").and_then(Value::as_bool) == Some(true)
        || (!outstanding && CONFIRMED.contains(&status.as_str()));
    if !get_text(&raw, &["completed_at", "completedAt"]).is_empty() {
        confirmed = true;
        outstanding = false;
    } else if !get_text(&raw, &["due_date", "dueDate"]).is_empty() {
        outstanding = true;
    }
    let mut org_name = get_text(&raw, &["organization_name", "organizationName", "account_name", "accountName"]);
    if org_name.is_empty() {
        org_name = get_text(fields_ref, &["organization_name", "organizationName", "account_name", "accountName"]);
    }
    let mut role = get_text(&raw, &["role", "job_title", "jobTitle"]);
    if role.is_empty() {
        role = get_text(fields_ref, &["role", "job_title", "jobTitle"]);
    }
    let mut relation_id = get_text(&raw, &["relation_id", "relationId", "membership_id", "membershipId"]);
    if relation_id.is_empty() {
        relation_id = get_text(fields_ref, &["relation_id", "relationId", "membership_id", "membershipId"]);
    }
    let source_url = safe_url(&get_text(&raw, &["source_url", "sourceUrl", "url"]));
    let source_url = if source_url.is_empty() {
        default_source_url(&origin, &origin_id, &ids)
    } else {
        source_url
    };
    Some(Entry {
        key: format!("{origin}/{origin_id}"),
        origin,
        origin_id,
        kind,
        at,
        due_at,
        status,
        outstanding,
        confirmed,
        subject: get_text(&raw, &["subject", "title", "name", "ticket_number", "ticketNumber"]),
        description: get_text(&raw, &["description", "body", "summary", "notes"]),
        organization_id: get_text(&raw, &["organization_id", "organizationId", "account_id", "accountId"]),
        organization_name: org_name,
        role,
        relation_id,
        mirror_key: get_text(&raw, &["mirror_key", "mirrorKey", "canonical_id", "canonicalId"]),
        source_url,
        person_ids: ids,
        ..Entry::default()
    })
}

fn source_rank(origin: &str) -> usize {
    match SOURCE_ORDER.iter().position(|name| *name == origin) {
        Some(index) => index,
        None => SOURCE_ORDER.len(),
    }
}

fn same_shape(left: &Entry, right: &Entry) -> bool {
    (
        left.at,
        &left.status,
        &left.organization_name,
        &left.role,
    ) == (
        right.at,
        &right.status,
        &right.organization_name,
        &right.role,
    )
}

fn dedupe_events(events: Vec<Entry>) -> (Vec<Entry>, usize, usize) {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: BTreeMap<String, Entry> = BTreeMap::new();
    let mut collapsed = 0;
    for event in events {
        if !by_key.contains_key(&event.key) {
            order.push(event.key.clone());
            by_key.insert(event.key.clone(), event);
            continue;
        }
        let existing = match by_key.remove(&event.key) {
            Some(found) => found,
            None => continue,
        };
        let keep_new = source_rank(&event.origin) < source_rank(&existing.origin);
        let (mut keep, drop) = if keep_new {
            (event, existing)
        } else {
            (existing, event)
        };
        let mut mirrors = keep.mirrors.clone();
        mirrors.extend(drop.mirrors.clone());
        mirrors.push(drop.key.clone());
        keep.mirrors = mirrors;
        if !same_shape(&keep, &drop) {
            keep.conflict = true;
        }
        keep.outstanding = keep.outstanding || drop.outstanding;
        keep.confirmed = keep.confirmed || drop.confirmed;
        by_key.insert(keep.key.clone(), keep);
        collapsed += 1;
    }
    let mut singles = Vec::new();
    let mut mirror_groups: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for key in &order {
        if let Some(event) = by_key.get(key) {
            if event.mirror_key.is_empty() {
                singles.push(event.clone());
            } else {
                mirror_groups
                    .entry(event.mirror_key.clone())
                    .or_default()
                    .push(event.clone());
            }
        }
    }
    let mut conflicts = 0;
    for mut group in mirror_groups.into_values() {
        group.sort_by_key(|event| source_rank(&event.origin));
        if group.is_empty() {
            continue;
        }
        let mut keep = group[0].clone();
        let rest: Vec<Entry> = group[1..].to_vec();
        collapsed += rest.len();
        if rest.iter().any(|event| !same_shape(&keep, event)) {
            keep.conflict = true;
            conflicts += 1;
        }
        for event in &rest {
            keep.mirrors.push(event.key.clone());
        }
        keep.cross_source = true;
        let origins: BTreeSet<&str> = group.iter().map(|event| event.origin.as_str()).collect();
        keep.mirror_count = origins.len();
        keep.outstanding = group.iter().any(|event| event.outstanding);
        keep.confirmed = group.iter().any(|event| event.confirmed);
        singles.push(keep);
    }
    (singles, collapsed, conflicts)
}

fn resolve_relation<'a>(event: &Entry, memberships: &'a [Membership], ids: &BTreeSet<String>) -> (String, Option<&'a Membership>, Vec<&'a Membership>) {
    let relevant: Vec<&Membership> = memberships
        .iter()
        .filter(|membership| membership.person_id.is_empty() || ids.contains(&membership.person_id))
        .collect();
    if !event.relation_id.is_empty() {
        let found = relevant.iter().copied().find(|membership| membership.id == event.relation_id);
        return match found {
            Some(relation) if covers(relation, event.at) => ("ok".to_string(), Some(relation), Vec::new()),
            _ => ("out-of-range".to_string(), None, Vec::new()),
        };
    }
    let Some(at) = event.at else {
        return ("undated".to_string(), None, Vec::new());
    };
    let active: Vec<&Membership> = relevant
        .into_iter()
        .filter(|membership| covers(membership, Some(at)))
        .collect();
    if active.len() > 1 {
        return ("concurrent".to_string(), None, active);
    }
    if active.len() == 1 {
        return ("ok".to_string(), Some(active[0]), Vec::new());
    }
    ("none".to_string(), None, Vec::new())
}

fn describe_entry(mut event: Entry, memberships: &[Membership], ids: &BTreeSet<String>) -> Entry {
    let (code, membership, active) = resolve_relation(&event, memberships, ids);
    if code == "concurrent" {
        event.role_name = active
            .iter()
            .map(|item| item.role.clone())
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(" + ");
        event.organization_name = active
            .iter()
            .map(|item| item.organization_name.clone())
            .filter(|value| !value.is_empty())
            .collect::<Vec<_>>()
            .join(" + ");
        event.relation_code = "concurrent".to_string();
    } else {
        let mut role = event.role.clone();
        if role.is_empty() {
            if let Some(found) = membership {
                role = found.role.clone();
            }
        }
        let mut org = event.organization_name.clone();
        if org.is_empty() {
            if let Some(found) = membership {
                org = found.organization_name.clone();
            }
        }
        event.role_name = role;
        event.organization_name = org;
        event.relation_code = code;
    }
    event
}

pub fn build_history(contact: &Value, records: &Value, errors: &Value) -> History {
    let ids = identity_set(contact);
    let memberships = contact_memberships(contact);
    let mut sources = Vec::new();
    let mut raw_events = Vec::new();
    let mut unlinked = 0;
    for source in SOURCE_ORDER {
        let list = match records.get(source) {
            Some(Value::Array(items)) => items.clone(),
            _ => Vec::new(),
        };
        let error = text(errors.get(source));
        sources.push(SourceInfo {
            id: source.to_string(),
            count: list.len(),
            error: error.clone(),
        });
        for raw in list {
            let Some(event) = normalize_record(&raw, source) else {
                continue;
            };
            if !event.person_ids.iter().any(|id| ids.contains(id)) {
                unlinked += 1;
                continue;
            }
            raw_events.push(event);
        }
    }
    let (items, collapsed, conflicts) = dedupe_events(raw_events);
    let mut entries: Vec<Entry> = items
        .into_iter()
        .map(|event| describe_entry(event, &memberships, &ids))
        .collect();
    entries.sort_by(|left, right| match (left.at, right.at) {
        (None, None) => left.key.cmp(&right.key),
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(a), Some(b)) => a.cmp(&b),
    });
    let dated: Vec<&Entry> = entries.iter().filter(|entry| entry.at.is_some()).collect();
    let confirmed: Vec<&Entry> = dated.iter().copied().filter(|entry| entry.confirmed).collect();
    let latest = confirmed.last().map(|entry| (*entry).clone());
    let mut open: Vec<Entry> = entries
        .iter()
        .filter(|entry| entry.outstanding)
        .cloned()
        .collect();
    open.sort_by(|left, right| {
        let left_time = left.due_at.or(left.at);
        let right_time = right.due_at.or(right.at);
        match (left_time, right_time) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (Some(_), None) => std::cmp::Ordering::Less,
            (Some(a), Some(b)) => a.cmp(&b),
        }
    });
    let next = open.first().cloned();
    let mut organizations: Vec<String> = Vec::new();
    for entry in &entries {
        let value = if entry.organization_id.is_empty() {
            entry.organization_name.clone()
        } else {
            entry.organization_id.clone()
        };
        if !value.is_empty() && !organizations.contains(&value) {
            organizations.push(value);
        }
    }
    let failed: Vec<String> = sources
        .iter()
        .filter(|source| !source.error.is_empty())
        .map(|source| source.id.clone())
        .collect();
    History {
        contact_id: get_text(contact, &["id"]),
        entries,
        latest,
        next,
        organizations,
        sources,
        memberships,
        collapsed,
        conflicts,
        unlinked,
        partial: !failed.is_empty(),
        failed,
    }
}

pub fn filter_entries(entries: &[Entry], organization: &str, source: &str, outstanding: bool) -> Vec<Entry> {
    entries
        .iter()
        .filter(|entry| {
            let org = if entry.organization_id.is_empty() {
                entry.organization_name.clone()
            } else {
                entry.organization_id.clone()
            };
            if !organization.is_empty() && organization != "all" {
                if organization == "__none__" {
                    if !org.is_empty() {
                        return false;
                    }
                } else if org != organization {
                    return false;
                }
            }
            if !source.is_empty() && source != "all" && entry.origin != source {
                return false;
            }
            if outstanding && !entry.outstanding {
                return false;
            }
            true
        })
        .cloned()
        .collect()
}

pub fn day_key(ms: i64) -> String {
    let days = (ms / 86_400_000) as i32;
    iso_day(days)
}

pub fn date_label(ms: Option<i64>) -> String {
    match ms {
        Some(value) => {
            let (y, m, d) = common::civil_from_days((value / 86_400_000) as i32);
            format!("{y:04}-{m:02}-{d:02}")
        }
        None => "Date not recorded".to_string(),
    }
}
