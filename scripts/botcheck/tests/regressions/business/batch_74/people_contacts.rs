use serde_json::json;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub struct Person {
    pub id: String,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub mobile: String,
    pub company: String,
    pub job_title: String,
    pub title: String,
    pub notes: String,
    pub tags: Vec<String>,
    pub shared_email: bool,
    pub duplicate_ids: Vec<String>,
}

impl Person {
    pub fn new(id: &str, first: &str, last: &str, email: &str, phone: &str) -> Self {
        Self {
            id: id.to_string(),
            first_name: first.to_string(),
            last_name: last.to_string(),
            email: email.to_string(),
            phone: phone.to_string(),
            mobile: String::new(),
            company: String::new(),
            job_title: String::new(),
            title: String::new(),
            notes: String::new(),
            tags: Vec::new(),
            shared_email: false,
            duplicate_ids: Vec::new(),
        }
    }

    pub fn name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
            .trim()
            .to_string()
    }
}

#[derive(Clone, Debug)]
pub struct PostBody {
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub phone: String,
    pub company: String,
    pub job_title: String,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub id: String,
    pub duplicate_badge: bool,
    pub shared_badge: bool,
}

#[derive(Clone, Debug)]
pub struct ProfileView {
    pub name: String,
    pub phone: String,
    pub email: String,
    pub shared_badge: bool,
    pub merge_hidden: bool,
    pub detail_text: String,
}

pub struct DedupeResult {
    pub items: Vec<Person>,
    pub index: HashMap<String, String>,
}

pub fn clean(value: &str) -> String {
    value
        .trim()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn mailbox(email: &str) -> String {
    email.trim().to_lowercase()
}

pub fn digits(value: &str) -> String {
    value.chars().filter(|ch| ch.is_ascii_digit()).collect()
}

pub fn identity_key(contact: &Person) -> Option<String> {
    let first = clean(&contact.first_name);
    let last = clean(&contact.last_name);
    let email = mailbox(&contact.email);
    let mut phones: Vec<String> = Vec::new();
    for phone in [&contact.phone, &contact.mobile] {
        let cleaned = digits(phone);
        if !cleaned.is_empty() && !phones.contains(&cleaned) {
            phones.push(cleaned);
        }
    }
    phones.sort();
    if (first.is_empty() && last.is_empty())
        || (email.is_empty() && phones.is_empty())
    {
        return None;
    }
    let value = json!([first, last, email, phones]);
    match serde_json::to_string(&value) {
        Ok(text) => Some(text),
        Err(_) => None,
    }
}

fn filled_fields(contact: &Person) -> usize {
    [
        &contact.first_name,
        &contact.last_name,
        &contact.email,
        &contact.phone,
        &contact.mobile,
        &contact.company,
        &contact.title,
        &contact.notes,
    ]
    .iter()
    .filter(|value| !value.trim().is_empty())
    .count()
}

fn preferred(left: Person, right: Person) -> Person {
    let left_score = filled_fields(&left);
    let right_score = filled_fields(&right);
    if right_score > left_score || (right_score == left_score && right.id < left.id) {
        right
    } else {
        left
    }
}

pub fn dedupe_contacts(list: &[Person]) -> DedupeResult {
    let mut order: Vec<String> = Vec::new();
    let mut records: HashMap<String, Person> = HashMap::new();
    for contact in list {
        if contact.id.is_empty() {
            continue;
        }
        let previous = records.get(&contact.id).cloned();
        match previous {
            Some(existing) => {
                records.insert(contact.id.clone(), preferred(existing, contact.clone()));
            }
            None => {
                order.push(contact.id.clone());
                records.insert(contact.id.clone(), contact.clone());
            }
        }
    }
    let mut group_order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<Person>> = HashMap::new();
    for id in &order {
        let contact = match records.get(id) {
            Some(value) => value.clone(),
            None => continue,
        };
        let key = match identity_key(&contact) {
            Some(value) => value,
            None => format!("#{id}"),
        };
        if let Some(group) = groups.get_mut(&key) {
            group.push(contact);
        } else {
            group_order.push(key.clone());
            groups.insert(key, vec![contact]);
        }
    }
    let mut items: Vec<Person> = Vec::new();
    let mut index: HashMap<String, String> = HashMap::new();
    let mut mailbox_counts: HashMap<String, usize> = HashMap::new();
    for key in group_order {
        let group = match groups.get(&key) {
            Some(value) => value.clone(),
            None => continue,
        };
        let mut primary = group[0].clone();
        for record in group.iter().skip(1) {
            primary = preferred(primary, record.clone());
        }
        let mut duplicate_ids: Vec<String> = group
            .iter()
            .filter(|record| record.id != primary.id)
            .map(|record| record.id.clone())
            .collect();
        duplicate_ids.sort();
        for record in &group {
            index.insert(record.id.clone(), primary.id.clone());
        }
        let mut item = primary.clone();
        item.duplicate_ids = duplicate_ids;
        item.shared_email = false;
        let address = mailbox(&primary.email);
        if !address.is_empty() {
            let count = mailbox_counts.get(&address).cloned().map_or(0, |value| value);
            mailbox_counts.insert(address, count + 1);
        }
        items.push(item);
    }
    for item in &mut items {
        let address = mailbox(&item.email);
        let count = mailbox_counts.get(&address).cloned().map_or(0, |value| value);
        item.shared_email = count > 1;
    }
    DedupeResult { items, index }
}
