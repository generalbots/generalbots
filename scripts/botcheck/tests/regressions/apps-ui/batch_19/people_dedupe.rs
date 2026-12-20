use super::check;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
struct Contact {
    id: String,
    first: String,
    last: String,
    email: String,
    phone: String,
    mobile: String,
    company: String,
    title: String,
    notes: String,
    duplicate_ids: Vec<String>,
    shared_email: bool,
}

fn clean(value: &str) -> String {
    let collapsed = value.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.to_lowercase()
}

fn mailbox(contact: &Contact) -> String {
    contact.email.trim().to_lowercase()
}

fn digits(value: &str) -> String {
    value.chars().filter(|ch| ch.is_ascii_digit()).collect()
}

fn identity_key(contact: &Contact) -> Option<String> {
    let first = clean(&contact.first);
    let last = clean(&contact.last);
    let email = mailbox(contact);
    let mut phones: Vec<String> = [digits(&contact.phone), digits(&contact.mobile)]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    phones.sort();
    if (first.is_empty() && last.is_empty()) || (email.is_empty() && phones.is_empty()) {
        return None;
    }
    let mut parts = vec![
        Value::String(first),
        Value::String(last),
        Value::String(email),
    ];
    parts.push(Value::Array(
        phones.into_iter().map(Value::String).collect(),
    ));
    serde_json::to_string(&Value::Array(parts)).ok()
}

fn filled_fields(contact: &Contact) -> i64 {
    [
        &contact.first,
        &contact.last,
        &contact.email,
        &contact.phone,
        &contact.mobile,
        &contact.company,
        &contact.title,
        &contact.notes,
    ]
    .iter()
    .filter(|value| !value.trim().is_empty())
    .count() as i64
}

fn preferred<'a>(left: &'a Contact, right: &'a Contact) -> &'a Contact {
    let difference = filled_fields(right) - filled_fields(left);
    if difference > 0 || (difference == 0 && right.id < left.id) {
        right
    } else {
        left
    }
}

struct DedupeResult {
    items: Vec<Contact>,
    index: BTreeMap<String, String>,
}

fn dedupe_contacts(list: Vec<Contact>) -> DedupeResult {
    let mut order: Vec<String> = Vec::new();
    let mut records: BTreeMap<String, Contact> = BTreeMap::new();
    for contact in list {
        if contact.id.is_empty() {
            continue;
        }
        match records.get(&contact.id) {
            Some(previous) => {
                let chosen = (*preferred(previous, &contact)).clone();
                records.insert(contact.id.clone(), chosen);
            }
            None => {
                order.push(contact.id.clone());
                records.insert(contact.id.clone(), contact);
            }
        }
    }
    let mut group_order: Vec<String> = Vec::new();
    let mut groups: BTreeMap<String, Vec<Contact>> = BTreeMap::new();
    for id in &order {
        if let Some(contact) = records.get(id) {
            let key = match identity_key(contact) {
                Some(key) => format!("identity:{key}"),
                None => format!("contact:{}", contact.id),
            };
            if !groups.contains_key(&key) {
                group_order.push(key.clone());
            }
            groups.entry(key).or_default().push(contact.clone());
        }
    }
    let mut items = Vec::new();
    let mut index = BTreeMap::new();
    let mut mailbox_counts: BTreeMap<String, i64> = BTreeMap::new();
    for key in group_order {
        let group = match groups.get(&key) {
            Some(group) => group,
            None => continue,
        };
        let mut primary = &group[0];
        for contact in &group[1..] {
            primary = preferred(primary, contact);
        }
        let mut duplicate_ids: Vec<String> = group
            .iter()
            .filter(|record| record.id != primary.id)
            .map(|record| record.id.clone())
            .collect();
        duplicate_ids.sort();
        for record in group {
            index.insert(record.id.clone(), primary.id.clone());
        }
        let mut item = (*primary).clone();
        item.duplicate_ids = duplicate_ids;
        let email = mailbox(primary);
        if !email.is_empty() {
            *mailbox_counts.entry(email).or_insert(0) += 1;
        }
        items.push(item);
    }
    for item in &mut items {
        item.shared_email = *mailbox_counts.get(&mailbox(item)).unwrap_or(&0) > 1;
    }
    DedupeResult { items, index }
}

fn contact(
    id: &str,
    first: &str,
    last: &str,
    email: &str,
    phone: &str,
    company: &str,
    title: &str,
    notes: &str,
) -> Contact {
    Contact {
        id: id.to_string(),
        first: first.to_string(),
        last: last.to_string(),
        email: email.to_string(),
        phone: phone.to_string(),
        mobile: String::new(),
        company: company.to_string(),
        title: title.to_string(),
        notes: notes.to_string(),
        duplicate_ids: Vec::new(),
        shared_email: false,
    }
}

pub fn run() {
    let rich = contact("1", "Ana", "Souza", "A@Example.com", "", "Acme", "Developer", "");
    let thin = contact("2", "Ana", "Souza", "a@example.com", "", "", "", "");
    let other = contact("3", "Bia", "Lima", "b@example.com", "", "", "", "");
    let phone_a = contact("4", "Caio", "Reis", "", "+55 11 9999-0000", "", "", "");
    let phone_b = contact("5", "Caio", "Reis", "", "551199990000", "", "", "");
    let no_key = contact("6", "", "", "", "", "", "", "");

    let result = dedupe_contacts(vec![thin, rich, other, phone_a, phone_b, no_key]);
    check(result.items.len() == 4, "duplicates collapse to one row each");
    let primary = result.items.iter().find(|contact| contact.id == "1");
    check(primary.is_some(), "the richest record survives");
    if let Some(primary) = primary {
        check(
            primary.duplicate_ids == vec!["2".to_string()],
            "the duplicate id is kept for an explicit merge",
        );
    }
    check(
        result.index.get("2").map(String::as_str) == Some("1"),
        "the duplicate resolves to its primary",
    );
    check(
        result.items.iter().any(|contact| contact.id == "3"),
        "distinct people stay separate",
    );
    check(
        result.index.get("4").map(String::as_str) == Some("4"),
        "the primary id resolves to itself",
    );
    if let Some(four) = result.items.iter().find(|contact| contact.id == "4") {
        check(
            four.duplicate_ids == vec!["5".to_string()],
            "name + normalized phone also de-duplicates",
        );
    } else {
        check(false, "row 4 missing");
    }
    check(
        result.items.iter().any(|contact| contact.id == "6"),
        "a row without a key is never dropped",
    );

    let empty = dedupe_contacts(Vec::new());
    check(empty.items.is_empty(), "an empty directory stays empty");
}
