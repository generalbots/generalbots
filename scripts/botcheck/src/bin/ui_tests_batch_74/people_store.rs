use super::people_contacts::{
    dedupe_contacts, digits, identity_key, mailbox, Person, PostBody, ProfileView, Card,
};
use std::collections::{HashMap, HashSet};

pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        if in_quotes {
            if ch == '"' && index + 1 < chars.len() && chars[index + 1] == '"' {
                current.push('"');
                index += 1;
            } else if ch == '"' {
                in_quotes = false;
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            out.push(current.clone());
            current.clear();
        } else {
            current.push(ch);
        }
        index += 1;
    }
    out.push(current);
    out
}

pub struct PeopleStore {
    pub rows: Vec<Person>,
    pub contacts: Vec<Person>,
    pub directory_all: Vec<Person>,
    pub duplicate_index: HashMap<String, String>,
    pub posts: Vec<PostBody>,
    pub current_contact: Option<Person>,
    next_id: i32,
}

impl PeopleStore {
    pub fn new(rows: Vec<Person>) -> Self {
        Self {
            rows,
            contacts: Vec::new(),
            directory_all: Vec::new(),
            duplicate_index: HashMap::new(),
            posts: Vec::new(),
            current_contact: None,
            next_id: 900,
        }
    }

    pub fn load(&mut self) {
        let normalized: Vec<Person> = self.rows.clone();
        let deduped = dedupe_contacts(&normalized);
        self.directory_all = normalized;
        self.duplicate_index = deduped.index;
        self.contacts = deduped.items;
    }

    pub fn set_rows(&mut self, rows: Vec<Person>) {
        self.rows = rows;
    }

    fn haystack(contact: &Person) -> String {
        [
            contact.first_name.as_str(),
            contact.last_name.as_str(),
            contact.email.as_str(),
            contact.company.as_str(),
            contact.title.as_str(),
            contact.job_title.as_str(),
        ]
        .join(" ")
    }

    pub fn cards(&self, name_filter: &str) -> Vec<Card> {
        let query = name_filter.trim().to_lowercase();
        self.contacts
            .iter()
            .filter(|contact| {
                query.is_empty()
                    || Self::haystack(contact)
                        .to_lowercase()
                        .contains(&query)
            })
            .map(|contact| Card {
                id: contact.id.clone(),
                duplicate_badge: !contact.duplicate_ids.is_empty(),
                shared_badge: contact.shared_email,
            })
            .collect()
    }

    fn find_contact(&self, id: &str) -> Option<Person> {
        for contact in self
            .directory_all
            .iter()
            .chain(self.contacts.iter())
        {
            if contact.id == id {
                return Some(contact.clone());
            }
        }
        None
    }

    pub fn duplicate_records(&self, contact: &Person) -> Vec<Person> {
        let key = identity_key(contact);
        let mut exact = Vec::new();
        for id in &contact.duplicate_ids {
            if let Some(record) = self.find_contact(id) {
                if key.is_some() && identity_key(&record) == key {
                    exact.push(record);
                }
            }
        }
        if !exact.is_empty() {
            return exact;
        }
        let name = contact.name().to_lowercase();
        let email = mailbox(&contact.email);
        if name.is_empty() || email.is_empty() {
            return Vec::new();
        }
        let mut pool: Vec<&Person> = self
            .directory_all
            .iter()
            .chain(self.contacts.iter())
            .collect();
        let mut seen: HashSet<String> = HashSet::new();
        let mut found: Vec<Person> = Vec::new();
        for record in pool.drain(..) {
            if record.id == contact.id {
                continue;
            }
            if record.name().trim().to_lowercase() != name || mailbox(&record.email) != email {
                continue;
            }
            if seen.insert(record.id.clone()) {
                found.push(record.clone());
            }
        }
        found
    }

    pub fn show_contact(&mut self, id: &str) -> Option<ProfileView> {
        let contact = self.find_contact(id)?;
        self.current_contact = Some(contact.clone());
        let duplicates = self.duplicate_records(&contact);
        let merge_hidden = duplicates.is_empty();
        let mut text = String::new();
        for part in [
            contact.name(),
            contact.title.clone(),
            contact.company.clone(),
            contact.email.clone(),
            if contact.phone.is_empty() {
                contact.mobile.clone()
            } else {
                contact.phone.clone()
            },
        ] {
            if !part.is_empty() {
                text.push_str(&part);
                text.push(' ');
            }
        }
        if contact.shared_email {
            text.push_str("Shared email address ");
        }
        if !duplicates.is_empty() {
            let names: Vec<String> = duplicates.iter().map(|record| record.name()).collect();
            text.push_str(&format!("Possible duplicate of {}", names.join(", ")));
        }
        Some(ProfileView {
            name: contact.name(),
            phone: if contact.phone.is_empty() {
                contact.mobile.clone()
            } else {
                contact.phone.clone()
            },
            email: contact.email.clone(),
            shared_badge: contact.shared_email,
            merge_hidden,
            detail_text: text,
        })
    }

    pub fn import_csv(&mut self, text: &str) {
        let lines: Vec<&str> = text
            .split('\n')
            .map(|line| line.trim_end_matches('\r'))
            .filter(|line| !line.trim().is_empty())
            .collect();
        if lines.len() < 2 {
            return;
        }
        let headers: Vec<String> = parse_csv_line(lines[0])
            .into_iter()
            .map(|header| header.to_lowercase().trim().to_string())
            .collect();
        let mut known: HashSet<String> = HashSet::new();
        for contact in &self.rows {
            if let Some(key) = identity_key(contact) {
                known.insert(key);
            }
        }
        for line in lines.iter().skip(1) {
            let cols = parse_csv_line(line);
            let mut row: HashMap<String, String> = HashMap::new();
            for (index, header) in headers.iter().enumerate() {
                let value = match cols.get(index) {
                    Some(value) => value.clone(),
                    None => String::new(),
                };
                row.insert(header.clone(), value);
            }
            let get = |keys: &[&str]| -> String {
                for key in keys {
                    if let Some(value) = row.get(*key) {
                        if !value.is_empty() {
                            return value.clone();
                        }
                    }
                }
                String::new()
            };
            let data = Person::new(
                "",
                &get(&["first name", "firstname", "first_name"]),
                &get(&["last name", "lastname", "last_name"]),
                &get(&["email"]),
                &get(&["phone"]),
            );
            let key = identity_key(&data);
            if key.is_none() && data.email.trim().is_empty() && digits(&data.phone).is_empty() {
                continue;
            }
            if let Some(value) = &key {
                if known.contains(value) {
                    continue;
                }
            }
            let title = get(&["title", "job title"]);
            self.posts.push(PostBody {
                first_name: data.first_name.clone(),
                last_name: data.last_name.clone(),
                email: data.email.clone(),
                phone: data.phone.clone(),
                company: get(&["company"]),
                job_title: title.clone(),
            });
            let id = self.next_id.to_string();
            self.next_id += 1;
            let mut created = data.clone();
            created.id = id;
            created.company = get(&["company"]);
            created.job_title = title.clone();
            created.title = title;
            self.rows.push(created);
            if let Some(value) = key {
                known.insert(value);
            }
        }
        self.load();
    }
}
