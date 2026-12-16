//! Pure recipient-address helpers (#3483), reimplemented from
//! `mail/modules/06b_recipient_chips.js`.

use regex::Regex;

pub struct Address {
    pub name: String,
    pub email: String,
}

pub fn split_address(raw: Option<&str>) -> Address {
    let mut token = raw.unwrap_or("").trim().to_string();
    while token.starts_with(',') || token.starts_with(';') {
        token.remove(0);
    }
    while token.ends_with(',') || token.ends_with(';') {
        token.pop();
    }
    let token = token.trim().to_string();
    if let Some(open) = token.find('<') {
        if let Some(close) = token.rfind('>') {
            if close > open {
                let mut name = token[..open].trim().to_string();
                if name.starts_with('"') {
                    name.remove(0);
                }
                if name.ends_with('"') {
                    name.pop();
                }
                let email = token[open + 1..close].trim().to_string();
                return Address { name, email };
            }
        }
    }
    Address {
        name: String::new(),
        email: token,
    }
}

pub fn is_valid(email: Option<&str>) -> bool {
    let value = email.unwrap_or("").trim();
    if value.is_empty() || value.len() > 254 {
        return false;
    }
    if Regex::new(r"\s").expect("valid regex").is_match(value) {
        return false;
    }
    Regex::new(r"^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$")
        .expect("valid regex")
        .is_match(value)
}

pub fn split_tokens(text: Option<&str>) -> Vec<String> {
    text.unwrap_or("")
        .split(|c| matches!(c, ',' | ';' | '\n' | '\r'))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}
