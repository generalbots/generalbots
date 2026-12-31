//! Normalize grouped BRL and English amounts without guessing at broken groups.
pub(super) fn normalize_decimal_text(raw: &str) -> String {
    let text = raw.trim().replace('\u{00a0}', " ");
    let decimal = match (text.rfind(','), text.rfind('.')) {
        (Some(c), Some(d)) => Some(if c > d { ',' } else { '.' }),
        (Some(_), None) if text.matches(',').count() == 1 => Some(','),
        (None, Some(_)) if text.matches('.').count() == 1 => Some('.'),
        _ => None,
    };
    let (integer, fraction) = decimal
        .and_then(|sep| text.split_once(sep))
        .map_or((text.as_str(), None), |(i, f)| (i, Some(f)));
    if fraction.is_some_and(|f| !f.bytes().all(|b| b.is_ascii_digit())) {
        return String::new();
    }
    let unsigned = integer.strip_prefix(['+', '-']).unwrap_or(integer);
    let mut result = integer.to_owned();
    if let Some(group) = unsigned.chars().find(|c| matches!(c, ',' | '.' | ' ')) {
        let mut groups = unsigned.split(group);
        let first = groups.next().unwrap_or_default();
        if !(1..=3).contains(&first.len())
            || !first.bytes().all(|b| b.is_ascii_digit())
            || !groups.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
        {
            return String::new();
        }
        result = integer.replace(group, "");
    }
    if let Some(fraction) = fraction {
        result.push('.');
        result.push_str(fraction);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::super::money::{
        format_percent, parse_exchange_rate, parse_money_minor, parse_percent,
    };

    #[test]
    fn localized_revenue_preserves_decimal_and_grouping() {
        for input in [
            "10.000.000,00",
            "10,000,000.00",
            "10 000 000",
            "10.000.000",
            "10,000,000",
        ] {
            assert_eq!(parse_money_minor(input, "BRL").ok(), Some(1_000_000_000));
        }
        assert_eq!(parse_money_minor("-1.234,56", "BRL").ok(), Some(-123456));
        for input in ["30,0%", "30.0 %"] {
            assert_eq!(
                parse_percent(input)
                    .map(|v| format_percent(&v))
                    .ok()
                    .as_deref(),
                Some("30")
            );
        }
    }

    #[test]
    fn malformed_groups_and_percent_as_money_are_rejected() {
        for input in [
            "1,2,3",
            "1..23",
            "1.23,45",
            "1,23.45",
            "1 2",
            "1,234.5.6",
            "30%%",
        ] {
            assert!(parse_money_minor(input, "BRL").is_err(), "{input}");
            assert!(parse_percent(input).is_err(), "{input}");
            assert!(parse_exchange_rate(input).is_err(), "{input}");
        }
        assert!(parse_money_minor("30%", "BRL").is_err());
        assert!(parse_exchange_rate("30%").is_err());
    }
}
