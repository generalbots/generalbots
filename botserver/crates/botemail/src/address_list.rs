//! Recipient list parsing for the send path (#3075 D2).
//!
//! The compose form and the "Reply all" button hand `/api/email/send` a
//! comma-separated list that may carry display names, e.g.
//! `"Eric <eric@example.com>, maria@example.com"`. Parsing the whole value as a
//! single [`Mailbox`] answered HTTP 500 `Invalid to address: Invalid input`;
//! each entry has to be parsed on its own and the separators that belong to a
//! quoted name or an angle-bracketed address have to be preserved.

use lettre::message::Mailbox;

use crate::models::EmailError;

/// Splits an address list on the separators mail clients accept (`;` is what
/// Outlook writes), ignoring commas/semicolons inside a quoted display name or
/// inside `<...>`.
pub fn split_list(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut quote: Option<char> = None;
    let mut in_angle = false;

    for (index, character) in value.char_indices() {
        match quote {
            Some(mark) => {
                if character == mark {
                    quote = None;
                }
            }
            None => match character {
                '"' => quote = Some('"'),
                '<' => in_angle = true,
                '>' => in_angle = false,
                ',' | ';' if !in_angle => {
                    if let Some(part) = value.get(start..index) {
                        parts.push(part);
                    }
                    start = index + character.len_utf8();
                }
                _ => {}
            },
        }
    }
    if let Some(part) = value.get(start..) {
        parts.push(part);
    }
    parts
}

/// Parses every entry of an address list, dropping duplicates. An entry that is
/// not a valid mailbox is reported with the exact token, so a typo names the
/// address that has to be fixed instead of a generic parse failure.
pub fn parse_address_list(value: &str, field: &str) -> Result<Vec<Mailbox>, EmailError> {
    let mut addresses: Vec<Mailbox> = Vec::new();
    for token in split_list(value) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let mailbox: Mailbox = token
            .parse()
            .map_err(|e| EmailError(format!("Invalid {field} address '{token}': {e}")))?;
        let email = mailbox.email.to_string();
        if addresses
            .iter()
            .any(|existing| existing.email.to_string().eq_ignore_ascii_case(&email))
        {
            continue;
        }
        addresses.push(mailbox);
    }
    Ok(addresses)
}

/// Extracts the bare addresses from a header value, tolerating display names
/// and entries this parser rejects (a stored header is not user input that can
/// be corrected; the pane must still answer the recipients it can read).
pub fn bare_addresses(value: &str) -> Vec<String> {
    let mut addresses: Vec<String> = Vec::new();
    for token in split_list(value) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let address = match token.parse::<Mailbox>() {
            Ok(mailbox) => mailbox.email.to_string(),
            Err(_) => match angle_address(token) {
                Some(found) => found,
                None => continue,
            },
        };
        if !address.contains('@') {
            continue;
        }
        if addresses
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&address))
        {
            continue;
        }
        addresses.push(address);
    }
    addresses
}

/// The address inside `Name <mailbox>` when the whole token did not parse.
fn angle_address(token: &str) -> Option<String> {
    let start = token.find('<')?;
    let rest = token.get(start + 1..)?;
    let end = rest.find('>')?;
    let address = rest.get(..end)?.trim();
    if address.is_empty() {
        None
    } else {
        Some(address.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::{bare_addresses, parse_address_list, split_list};

    #[test]
    fn splits_display_name_lists() {
        assert_eq!(
            split_list("Rodriguez <a@x.com>, maria@example.com"),
            vec!["Rodriguez <a@x.com>", " maria@example.com"]
        );
        assert_eq!(
            split_list("\"Doe, John\" <j@x.com>; b@x.com"),
            vec!["\"Doe, John\" <j@x.com>", " b@x.com"]
        );
    }

    #[test]
    fn parses_reply_all_payload() {
        let addresses = parse_address_list("Rodriguez <a@x.com>, maria@example.com", "to")
            .unwrap_or_default();
        assert_eq!(addresses.len(), 2);
        assert_eq!(addresses[0].email.to_string(), "a@x.com");
        assert_eq!(addresses[1].email.to_string(), "maria@example.com");
    }

    #[test]
    fn rejects_only_the_invalid_entry() {
        let error = parse_address_list("maria@example.com, not-an-address", "to")
            .err()
            .map(|e| e.0)
            .unwrap_or_default();
        assert!(error.contains("not-an-address"), "{error}");
    }

    #[test]
    fn bare_addresses_tolerates_stored_headers() {
        assert_eq!(
            bare_addresses("Rodriguez <a@x.com>, maria@example.com"),
            vec!["a@x.com", "maria@example.com"]
        );
        assert_eq!(bare_addresses(""), Vec::<String>::new());
    }
}
