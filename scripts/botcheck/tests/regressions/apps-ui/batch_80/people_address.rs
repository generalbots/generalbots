//! Port of `issue_4146_people_address_offline.js` (shared helper and wiring).

use crate::apps_ui::batch_80::batch_common::common::{Checks, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub struct MailAccount {
    pub id: String,
    pub email: String,
    pub is_primary: bool,
}

#[derive(Clone, Default)]
pub struct AddressConfig {
    pub gb_org_domain: Option<String>,
    pub product_config: BTreeMap<String, String>,
    pub meta_content: Option<String>,
    pub accounts: Vec<MailAccount>,
    pub selected_account: String,
    pub session_user_email: Option<String>,
    pub session_email: Option<String>,
}

fn product_keys() -> [&'static str; 7] {
    [
        "org_domain",
        "orgDomain",
        "organization_domain",
        "organizationDomain",
        "mail_domain",
        "mailDomain",
        "support_email",
    ]
}

pub fn clean_domain(value: &str) -> String {
    let trimmed = value.trim();
    let without_leading = trimmed.trim_start_matches('@');
    let domain = without_leading
        .trim_end_matches(|c| matches!(c, '.' | ',' | ';' | ':'))
        .to_lowercase();
    if domain.is_empty() || domain.len() > 253 {
        return String::new();
    }
    if domain.chars().any(|c| c.is_whitespace() || c == '@') {
        return String::new();
    }
    let pattern = r"^[a-z0-9](?:[a-z0-9-]*[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]*[a-z0-9])?)*$";
    match Regex::new(pattern) {
        Ok(re) if re.is_match(&domain) => domain,
        _ => String::new(),
    }
}

pub fn email_domain(address: &str) -> String {
    let value = address.trim();
    match value.rfind('@') {
        Some(index) if index > 0 => clean_domain(&value[index + 1..]),
        _ => String::new(),
    }
}

fn local_part(value: &str) -> String {
    let mut token = value.trim().to_string();
    if token.is_empty() {
        return String::new();
    }
    if token
        .chars()
        .any(|c| matches!(c, '<' | '>' | ',' | ';') || c.is_whitespace())
    {
        return String::new();
    }
    if let Some(index) = token.rfind('@') {
        if index + 1 < token.len() {
            return String::new();
        }
        token.truncate(index);
    }
    let pattern = r"(?i)^[a-z0-9!#$%&'*+/=?^_`{|}~-]+(?:\.[a-z0-9!#$%&'*+/=?^_`{|}~-]+)*$";
    match Regex::new(pattern) {
        Ok(re) if re.is_match(&token) => token,
        _ => String::new(),
    }
}

impl AddressConfig {
    fn configured_domain(&self, input_attr: Option<&str>) -> String {
        if let Some(attr) = input_attr {
            let direct = attr.trim();
            if !direct.is_empty() {
                let cleaned = clean_domain(direct);
                if !cleaned.is_empty() {
                    return cleaned;
                }
            }
        }
        if let Some(raw) = &self.gb_org_domain {
            let cleaned = clean_domain(raw);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
        for key in product_keys() {
            if let Some(raw) = self.product_config.get(key) {
                let cleaned = clean_domain(raw);
                if !cleaned.is_empty() {
                    return cleaned;
                }
                let from_email = email_domain(raw);
                if !from_email.is_empty() {
                    return from_email;
                }
            }
        }
        if let Some(meta) = &self.meta_content {
            let cleaned = clean_domain(meta);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
        String::new()
    }

    fn account_domain(&self) -> String {
        let mut chosen: Option<&MailAccount> = None;
        let mut fallback: Option<&MailAccount> = None;
        for account in &self.accounts {
            if !self.selected_account.is_empty() && account.id == self.selected_account {
                chosen = Some(account);
            }
            if fallback.is_none() || account.is_primary {
                fallback = Some(account);
            }
        }
        let selected = match chosen {
            Some(account) => Some(account),
            None => fallback,
        };
        match selected {
            Some(account) => email_domain(&account.email),
            None => String::new(),
        }
    }

    fn session_domain(&self) -> String {
        if let Some(email) = &self.session_user_email {
            let domain = email_domain(email);
            if !domain.is_empty() {
                return domain;
            }
        }
        match &self.session_email {
            Some(email) => email_domain(email),
            None => String::new(),
        }
    }

    pub fn domain(&self, input_attr: Option<&str>) -> String {
        let configured = self.configured_domain(input_attr);
        if !configured.is_empty() {
            return configured;
        }
        let account = self.account_domain();
        if !account.is_empty() {
            return account;
        }
        self.session_domain()
    }

    pub fn expand(&self, raw: &str, input_attr: Option<&str>) -> String {
        let token = raw.trim();
        if token.is_empty() {
            return token.to_string();
        }
        let open = token.find('<');
        let close = token.rfind('>');
        if let (Some(open_index), Some(close_index)) = (open, close) {
            if close_index > open_index {
                let inner = token[open_index + 1..close_index].trim().to_string();
                let full = self.expand(&inner, input_attr);
                if full == inner {
                    return token.to_string();
                }
                let prefix = match token.get(..open_index + 1) {
                    Some(slice) => slice.to_string(),
                    None => String::new(),
                };
                let suffix = match token.get(close_index..) {
                    Some(slice) => slice.to_string(),
                    None => String::new(),
                };
                return format!("{prefix}{full}{suffix}");
            }
        }
        let part = local_part(token);
        if part.is_empty() {
            return token.to_string();
        }
        let host = self.domain(input_attr);
        if host.is_empty() {
            token.to_string()
        } else {
            format!("{part}@{host}")
        }
    }

    pub fn looks_like_local_part(&self, value: &str) -> bool {
        !local_part(value).is_empty()
    }

    pub fn strong_match(&self, query: &str, items: &[(String, String)]) -> i32 {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() || items.is_empty() {
            return -1;
        }
        let mut exact_email = -1i32;
        let mut exact_name = -1i32;
        let local = match needle.rfind('@') {
            Some(index) => needle[..index].to_string(),
            None => needle.clone(),
        };
        let mut by_local = Vec::new();
        let mut by_prefix = Vec::new();
        for (index, (email_raw, name_raw)) in items.iter().enumerate() {
            let email = email_raw.trim().to_lowercase();
            let name = name_raw.trim().to_lowercase();
            if email == needle {
                exact_email = index as i32;
            }
            if name == needle {
                exact_name = index as i32;
            }
            let email_local = match email.find('@') {
                Some(at) => email[..at].to_string(),
                None => email.clone(),
            };
            if !local.is_empty() && email_local == local {
                by_local.push(index);
            }
            if email.starts_with(&needle) || name.starts_with(&needle) {
                by_prefix.push(index);
            }
        }
        if exact_email >= 0 {
            return exact_email;
        }
        if exact_name >= 0 {
            return exact_name;
        }
        if by_local.len() == 1 {
            return by_local[0] as i32;
        }
        if items.len() == 1 {
            return 0;
        }
        if by_prefix.len() == 1 {
            return by_prefix[0] as i32;
        }
        -1
    }
}

struct PlainField {
    value: String,
}

impl PlainField {
    fn press_enter(&mut self, helper: &AddressConfig) {
        self.value = helper.expand(&self.value, None);
    }

    fn blur(&mut self, helper: &AddressConfig) {
        self.value = helper.expand(&self.value, None);
    }
}

pub fn run(checks: &mut Checks) {
    let root = crate::apps_ui::batch_80::batch_common::common::repo_root();

    let mut config = AddressConfig::default();
    config.gb_org_domain = Some("@Pragmatismo.COM.BR".to_string());
    checks.check(config.domain(None) == "pragmatismo.com.br", "domain comes from injected config");
    checks.check(config.expand("eric", None) == "eric@pragmatismo.com.br", "bare local part expands");
    checks.check(config.expand("eric@", None) == "eric@pragmatismo.com.br", "trailing @ expands");

    let mut config = AddressConfig::default();
    config
        .product_config
        .insert("organization_domain".to_string(), "contoso.example".to_string());
    checks.check(config.domain(None) == "contoso.example", "product manifest organization_domain is a source");
    config.product_config.clear();
    config
        .product_config
        .insert("support_email".to_string(), "help@fabrikam.example".to_string());
    checks.check(config.domain(None) == "fabrikam.example", "support_email is an org source");
    checks.check(
        config.expand("ana", Some("@fabrikam.example")) == "ana@fabrikam.example",
        "data attribute is a configuration source",
    );
    config.product_config.clear();
    config.gb_org_domain = None;
    checks.check(
        config.expand("ana", Some("@fabrikam.example")) == "ana@fabrikam.example",
        "data attribute survives when script config is removed",
    );

    let mut config = AddressConfig::default();
    config.meta_content = Some("@meta.example".to_string());
    checks.check(config.domain(None) == "meta.example", "page meta tag supplies the domain");
    checks.check(config.expand("ana", None) == "ana@meta.example", "meta domain expands");

    let mut config = AddressConfig::default();
    config.accounts = vec![
        MailAccount {
            id: "a1".to_string(),
            email: "ana@first.example".to_string(),
            is_primary: true,
        },
        MailAccount {
            id: "a2".to_string(),
            email: "rep@selected.example".to_string(),
            is_primary: false,
        },
    ];
    config.selected_account = "a2".to_string();
    checks.check(config.domain(None) == "selected.example", "selected mailbox account wins");
    config.selected_account.clear();
    checks.check(config.domain(None) == "first.example", "primary account is the fallback");

    let mut config = AddressConfig::default();
    config.session_user_email = Some("owner@session.example".to_string());
    checks.check(config.domain(None) == "session.example", "session user is the last fallback");
    config.session_user_email = None;
    checks.check(config.domain(None).is_empty(), "no source gives no domain");
    checks.check(config.expand("eric", None) == "eric", "missing domain leaves local part untouched");

    let mut config = AddressConfig::default();
    config.gb_org_domain = Some("example.org".to_string());
    checks.check(config.expand("ana@other.example", None) == "ana@other.example", "full address unchanged");
    checks.check(
        config.expand("Ana Lima <ana>", None) == "Ana Lima <ana@example.org>",
        "display-name token expands only the address part",
    );
    checks.check(config.expand("Ana Lima", None) == "Ana Lima", "display name alone unchanged");
    checks.check(config.expand("", None).is_empty(), "empty input unchanged");
    checks.check(config.expand("ana@x", None) == "ana@x", "implicit domain address unchanged");

    checks.check(clean_domain("@Pragmatismo.COM.BR.") == "pragmatismo.com.br", "domains normalise");
    checks.check(clean_domain("not a domain").is_empty(), "spaces refused");
    checks.check(clean_domain("bad@domain").is_empty(), "embedded @ refused");
    checks.check(clean_domain("-bad.example").is_empty(), "leading hyphen refused");

    let config = AddressConfig::default();
    let rows = vec![
        ("ana@x.com".to_string(), "Ana Lima".to_string()),
        ("bia@y.com".to_string(), "Bia Souza".to_string()),
    ];
    checks.check(config.strong_match("ana@x.com", &rows) == 0, "strongMatch exact email");
    checks.check(config.strong_match("Ana Lima", &rows) == 0, "strongMatch exact name");
    checks.check(config.strong_match("ana", &rows) == 0, "strongMatch unique local part");
    checks.check(config.strong_match("bia", &rows) == 1, "strongMatch unique local part of row 2");
    checks.check(config.strong_match("", &rows) == -1, "strongMatch empty query");
    checks.check(config.strong_match("zz", &rows) == -1, "strongMatch no match");
    let single = vec![("person@x.com".to_string(), "Person".to_string())];
    checks.check(config.strong_match("pe", &single) == 0, "strongMatch one result is unambiguous");
    let ten = (0..10)
        .map(|index| {
            (
                format!("person{index}@x.com"),
                format!("Person {index}"),
            )
        })
        .collect::<Vec<_>>();
    checks.check(config.strong_match("pe", &ten) == -1, "strongMatch many prefixes stay a list");
    let twins = vec![
        ("ana@a.com".to_string(), String::new()),
        ("ana@b.com".to_string(), String::new()),
    ];
    checks.check(config.strong_match("ana", &twins) == -1, "strongMatch same local part is ambiguous");

    let mut config = AddressConfig::default();
    config.gb_org_domain = Some("example.org".to_string());
    let mut field = PlainField {
        value: "eric".to_string(),
    };
    field.press_enter(&config);
    checks.check(field.value == "eric@example.org", "Enter completes a plain email field");
    field.value = "ana@".to_string();
    field.blur(&config);
    checks.check(field.value == "ana@example.org", "blur completes a trailing @");
    field.value = "ana@other.example".to_string();
    field.blur(&config);
    checks.check(field.value == "ana@other.example", "a full address is untouched");

    let people_html = checks.read(&root, "botui/ui/suite/people/people.html");
    checks.check(
        people_html.find("/suite/js/people-address.js").map_or(false, |at| at > 0),
        "People loads the shared helper",
    );
    checks.check(
        people_html
            .find("/suite/people/people-address-bind.js")
            .map_or(false, |at| at > 0),
        "People loads the contact binding",
    );
    let bind = checks.read(&root, "botui/ui/suite/people/people-address-bind.js");
    checks.check(bind.contains("GBPeopleAddress"), "the contact form asks the shared helper");
    checks.check(bind.contains("input[name=\"email\"]"), "only the contact email field is attached");
    checks.check(!bind.contains("adv-search-email"), "the search filter is not an address input");

    let mail_html = checks.read(&root, "botui/ui/suite/mail/mail.html");
    let helper_at = mail_html.find("/suite/js/people-address.js");
    let suggest_at = mail_html.find("/suite/mail/modules/06_recipient_suggest.js");
    let chips_at = mail_html.find("/suite/mail/modules/06b_recipient_chips.js");
    checks.check(helper_at.map_or(false, |at| at > 0), "the shared helper is loaded");
    checks.check(
        match (helper_at, suggest_at, chips_at) {
            (Some(helper), Some(suggest), Some(chips)) => helper < suggest && helper < chips,
            _ => false,
        },
        "the helper loads before the suggestion and chip modules",
    );

    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/email.ftl");
        checks.file_contains(
            &root,
            &relative,
            "mail-recipient-domain-unknown = ",
            format!("{locale} has mail-recipient-domain-unknown"),
        );
    }
}
