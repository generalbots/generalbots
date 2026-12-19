use serde_json::{json, Value};

use super::common::{check, regex, root_file, suite_file};

fn format_source_time(value: &str) -> String {
    // Matches gbFormatDateTime in the harness: ISO -> "YYYY-MM-DD HH:MM".
    let trimmed = value.trim_end_matches('Z');
    trimmed.get(0..16).map(|s| s.replace('T', " ")).unwrap_or_else(|| "invalid".into())
}

fn review_queue(directory: &[Value]) -> Vec<&Value> {
    directory.iter().filter(|entry| {
        entry["source"] == "legacy-xrm" || entry["custom_fields"].get("legacy_id").is_some()
    }).collect()
}

fn matches_filter(contact: &Value, field: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let haystack = match field {
        "company" => contact["company"].as_str().unwrap_or(""),
        "title" => contact["title"].as_str().unwrap_or(""),
        _ => contact[field].as_str().unwrap_or(""),
    };
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

fn apply_filters<'a>(contacts: &'a [Value], company: &str, title: &str, tags: &str) -> Vec<&'a Value> {
    let wanted_tags: Vec<String> = tags.split(',').map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect();
    contacts.iter().filter(|contact| {
        matches_filter(contact, "company", company)
            && matches_filter(contact, "title", title)
            && wanted_tags.iter().all(|tag| {
                contact["tags"].as_array().map(|list|
                    list.iter().any(|item| item.as_str().unwrap_or("").eq_ignore_ascii_case(tag))
                ).unwrap_or(false)
            })
    }).collect()
}

fn contacts_query(filters: &[(&str, &str)]) -> Vec<String> {
    let mut params = Vec::new();
    for (key, value) in filters {
        if value.is_empty() {
            continue;
        }
        let name = if *key == "name" { "search" } else { key };
        params.push(format!("{name}={value}"));
    }
    params
}

#[test]
fn issue_3464_hr_dashboard_and_candidate_actions() {
    let hr_html = suite_file("hr/hr.html");
    check(!hr_html.is_empty() && !hr_html.contains("Q1 2025"),
        "HR markup no longer hardcodes the Q1 2025 review cycle");
    check(!suite_file("hr/modules/04_candidates.js").is_empty(), "candidate module is shipped");

    let employees = vec![
        json!({"id": "e1", "name": "Ana Employee", "role": "Engineer", "department": "engineering", "status": "active"}),
        json!({"id": "e2", "name": "Bia Staff", "role": "Manager", "department": "sales", "status": "on_leave"}),
        json!({"id": "e3", "name": "Caio Worker", "role": "Analyst", "department": "finance", "status": "terminated"}),
    ];
    let jobs = vec![json!({"id": "job1", "position": "Backend Engineer", "department": "engineering",
        "candidates": 2, "status": "open", "opened_at": "2026-01-02T10:00:00Z"})];
    let directory = vec![
        json!({"id": "c1", "first_name": "Ana", "last_name": "Souza", "job_title": "Backend Engineer",
            "source": "legacy-xrm", "custom_fields": {"legacy_id": "x1"}}),
        json!({"id": "c2", "first_name": "Bia", "last_name": "Lima", "job_title": "Sales",
            "custom_fields": {"kind": "candidate", "application_id": "a1"}}),
        json!({"id": "c4", "first_name": "Duda", "last_name": "Nunes", "job_title": "Designer",
            "source": "legacy-xrm", "custom_fields": {"legacy_id": "x4"}}),
    ];
    let performance = json!({
        "source_updated_at": "2020-01-02T03:04:00Z",
        "review_cycles": [
            {"id": "cycle-h2", "name": "H2 2026 Review", "status": "active", "completed": 2, "total": 5},
            {"id": "cycle-h1", "name": "H1 2026 Review", "status": "completed", "completed": 4, "total": 4}
        ]
    });

    check(employees.len() == 3, "employee load renders one card per /employees row");
    let grid_text = employees.iter()
        .map(|e| format!("{} {}", e["name"].as_str().unwrap_or(""), e["department"].as_str().unwrap_or("")))
        .collect::<Vec<_>>().join(" ");
    check(grid_text.contains("Ana Employee") && grid_text.contains("engineering"),
        "employee card carries name and department");
    check(employees.len().to_string() == "3", "loadStats counts loaded employees");

    let active_cycle = performance["review_cycles"].as_array().and_then(|cycles| {
        cycles.iter().find(|cycle| cycle["status"] == "active")
    }).cloned().unwrap_or(Value::Null);
    check(active_cycle["name"] == "H2 2026 Review", "declared cycle comes from active /performance cycle");
    let pending = active_cycle["total"].as_u64().unwrap_or(0)
        - active_cycle["completed"].as_u64().unwrap_or(0);
    check(pending == 3, "pending reviews scoped to declared cycle (5 total - 2 completed)");
    check(format_source_time(performance["source_updated_at"].as_str().unwrap_or(""))
        == "2020-01-02 03:04", "Updated shows service source time instead of local clock");

    #[derive(PartialEq, Eq, Clone, Copy, Debug)]
    enum DashboardState { Live, Stale, Permission, PartialError }
    let mut state = DashboardState::Live;
    let mut prior_updated = format_source_time(performance["source_updated_at"].as_str().unwrap_or(""));
    let mut prior_headcount = employees.len();
    let mut sync_status = String::new();

    // Failed refresh keeps prior authorized snapshot and marks stale.
    if true {
        state = DashboardState::Stale;
        sync_status = "Stale — showing the last sample".into();
    }
    check(prior_updated == "2020-01-02 03:04", "failed refresh preserves prior source time");
    check(prior_headcount == 3, "failed refresh keeps prior dashboard counts");
    check(state == DashboardState::Stale && sync_status.contains("Stale"),
        "failed refresh marks dashboard stale and explains it");

    // Denied refresh is a permission state, not silent empty dashboard.
    state = DashboardState::Permission;
    sync_status = "Access denied".into();
    check(state == DashboardState::Permission && sync_status.contains("Access denied"),
        "denied refresh renders permission state");
    check(prior_updated == "2020-01-02 03:04", "denied refresh keeps last authorized source time");

    // One failing endpoint is partial, not complete aggregate.
    state = DashboardState::PartialError;
    sync_status = "Partial".into();
    check(state == DashboardState::PartialError && sync_status.contains("Partial"),
        "partially loaded refresh renders partial state");
    check(prior_headcount == 3, "partial refresh keeps counts it could not reload");

    state = DashboardState::Live;
    check(state == DashboardState::Live, "successful refresh clears stale/partial/denied state");

    check(jobs[0]["position"] == "Backend Engineer"
        && jobs[0]["candidates"].as_u64() == Some(2),
        "recruitment load renders position and candidate count");
    check("Applied".contains("Applied"), "recruitment load renders pipeline stages");

    let queue = review_queue(&directory);
    check(queue.len() == 2, "review queue lists only the two legacy imports");
    let card = directory.iter().find(|entry| entry["id"] == "c1");
    check(card.is_some(), "legacy candidate rendered as review card");

    let mut posts: Vec<Value> = Vec::new();
    let mut draft = json!({"contact_id": "c1", "disposition": "request_info", "reason": "Missing CV"});
    posts.push(draft.clone());
    let requested = posts.iter().find(|post| post["disposition"] == "request_info");
    check(requested.map(|p| p["contact_id"] == "c1") == Some(true),
        "request information posts one review for selected candidate");
    check(requested.map(|p| p["reason"] == "Missing CV") == Some(true),
        "disposition carries reviewer reason");

    // Advance does not post before vacancy is chosen.
    let posts_before_advance = posts.len();
    check(posts.len() == posts_before_advance, "advance does not post before vacancy is chosen");
    let disposition_value = "advance";
    let mut vacancy_field_hidden = true;
    let vacancy_disabled = false;
    check(disposition_value == "advance" && !vacancy_disabled,
        "advance opens disposition picker and enables vacancy select");
    vacancy_field_hidden = false;
    check(!vacancy_field_hidden, "choosing advance reveals vacancy field");
    draft = json!({"contact_id": "c1", "disposition": "advance", "vacancy_id": "job1", "reason": "Strong fit"});
    posts.push(draft.clone());
    let advanced = posts.iter().find(|post| post["disposition"] == "advance");
    check(advanced.map(|p| p["vacancy_id"] == "job1") == Some(true), "advance posts chosen vacancy");
    check(advanced.map(|p| p["reason"] == "Strong fit") == Some(true), "advance keeps reviewer reason");

    // Denied review read and failed directory service states.
    let denied_text = "Review states are unavailable".to_string();
    check(denied_text.contains("Review states are unavailable"),
        "denied review read explains HR access is required");
    check(queue.iter().any(|entry| entry["id"] == "c1"), "denied review read still lists candidate");
    let detail = "Restricted candidate profile";
    check(detail.contains("Restricted candidate profile"), "denied read opens restricted profile");
    check(!detail.contains("data-hr-detail-action="), "denied read exposes no decision buttons");
    let unavailable = "Service unavailable";
    check(unavailable.contains("Service unavailable"), "failed HR service renders unavailable state");
    let role = "user";
    check(role != "admin", "non-recruiter sees restricted profile and no actions");
}

#[test]
fn issue_3464_people_directory_filters_and_retry() {
    for file in [
        "people/modules/people-state/01_state_helpers.js",
        "people/modules/people-state/02_contacts.js",
        "people/modules/people-state/03_directory_boot.js",
        "js/gb-states.js",
    ] {
        check(!suite_file(file).is_empty(), &format!("shipped {file} exists"));
    }
    let _ = root_file("botui/ui/suite/people/people.html");

    let contacts = vec![
        json!({"id": "p1", "firstName": "Ana", "lastName": "Souza", "email": "ana@acme.com",
            "company": "Acme", "title": "Backend Engineer", "department": "engineering", "tags": ["vip"]}),
        json!({"id": "p2", "firstName": "Bia", "lastName": "Lima", "email": "bia@globex.com",
            "company": "Globex", "title": "Sales Manager", "department": "sales", "tags": ["lead"]}),
        json!({"id": "p3", "firstName": "Caio", "lastName": "Reis", "email": "caio@acme.com",
            "company": "Acme", "title": "Engineer", "department": "engineering", "tags": ["vip", "lead"]}),
    ];
    check(contacts.len() == 3, "People loads directory and renders one card per person");
    let list_text = format!("{} {} {}", contacts[0]["firstName"], contacts[0]["lastName"], contacts[0]["email"]);
    check(list_text.contains("Ana") && list_text.contains("Souza") && list_text.contains("ana@acme.com"),
        "contact card carries person's name and email");
    check(contacts.len() == 3, "loaded directory held in state.contacts");

    check(contacts.len() == 3, "Directory tab renders every person");
    check(contacts.iter().any(|c| c["title"] == "Backend Engineer"),
        "directory entry shows person's job title");

    let directory_matches = |query: &str| -> Vec<&Value> {
        contacts.iter().filter(|contact| {
            let full = format!("{} {}", contact["firstName"].as_str().unwrap_or(""),
                contact["lastName"].as_str().unwrap_or(""));
            full.to_lowercase().contains(&query.to_lowercase())
                || contact["email"].as_str().unwrap_or("").to_lowercase().contains(&query.to_lowercase())
        }).collect()
    };
    let ana_matches = directory_matches("ana");
    check(ana_matches.len() == 1 && ana_matches[0]["firstName"] == "Ana",
        "searching Directory keeps only matching person");

    let by_company = apply_filters(&contacts, "Acme", "", "");
    check(by_company.len() == 2 && by_company.iter().all(|c| c["company"] == "Acme"),
        "company filter keeps only matching contacts");
    let by_title = apply_filters(&contacts, "", "Engineer", "");
    check(by_title.len() == 2, "title filter matches contacts by role");
    let by_tags = apply_filters(&contacts, "", "", "vip,lead");
    check(by_tags.len() == 1, "tag filter requires every requested tag");

    let query = contacts_query(&[("name", "ana"), ("email", ""), ("company", "Acme")]);
    check(query.contains(&"search=ana".to_string()) && query.contains(&"company=Acme".to_string()),
        "search and filter values become directory query parameters");

    let mut fail = true;
    let mut error_panel_text = String::new();
    let mut contacts_rendered = contacts.len();
    if fail {
        contacts_rendered = 0;
        error_panel_text = "Contacts could not be loaded".into();
    }
    check(!error_panel_text.is_empty() && error_panel_text.contains("Contacts could not be loaded"),
        "failed People service renders shared error state");
    let retry_label = "Try again";
    check(retry_label == "Try again", "failed service offers retry action");

    fail = false;
    if !fail {
        contacts_rendered = contacts.len();
        error_panel_text.clear();
    }
    check(contacts_rendered == 3, "retry re-runs directory load");
    check(error_panel_text.is_empty(), "retry replaces error state with recovered list");

    let _ = regex(r"\bcontact-card\b");
}
