//! Recipient normalisation shared by the SMTP delivery and the CRM activity
//! (#3083): `Ana <ana@x.com>, bob@y.com` becomes `ana@x.com`, `bob@y.com`.
//!
//! Case-insensitive de-duplication keeps one activity per contact and one
//! envelope recipient when the same address is written twice.

/// Splits a free-form `To` value into unique addresses, unwrapping
/// `Name <address>` forms and ignoring empty tokens.
pub(super) fn split_recipients(to: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut result: Vec<String> = Vec::new();
    for part in to.split([',', ';']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let address = part
            .rsplit_once('<')
            .and_then(|(_, tail)| tail.rsplit_once('>'))
            .map(|(addr, _)| addr.trim())
            .unwrap_or(part)
            .trim();
        if address.is_empty() {
            continue;
        }
        let key = address.to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        result.push(address.to_string());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::split_recipients;

    #[test]
    fn recipients_are_split_and_unwrapped() {
        assert_eq!(
            split_recipients("Ana <ana@x.com>, bob@y.com; ")
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            vec!["ana@x.com", "bob@y.com"]
        );
    }

    #[test]
    fn repeated_addresses_appear_once() {
        assert_eq!(
            split_recipients("Ana <ana@x.com>, ANA@X.COM"),
            vec!["ana@x.com".to_string()]
        );
    }
}
