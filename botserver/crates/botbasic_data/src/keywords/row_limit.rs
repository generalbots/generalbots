//! The row cap shared by the data keywords (`FIND`, `SEARCH`, `GET FROM`).
//!
//! Before this module every keyword carried its own silent `10`
//! (`LIMIT 10` built into the generated SQL), so a script that needs the top
//! twenty rows of a table received ten and no way to ask for more — the
//! clothing-retailer demo (#3229) read a truncated catalog and reported a
//! wrong count. The cap is now an explicit argument: the default is still the
//! historical ten, an explicit value is validated, and the number only ever
//! reaches the database as a bound integer parameter.
//!
//! Nothing here formats a limit into SQL: [`placeholder`] returns the `$n` of a
//! bound parameter and [`split_trailing_limit`] accepts whitespace-delimited
//! decimal digits only, so `LIMIT 20; DROP TABLE …` never becomes a cap and is
//! left to the filter parser, which refuses it.

use std::fmt;

/// Rows returned when the script does not ask for a different number.
pub const DEFAULT_ROW_LIMIT: i64 = 10;

/// Hard ceiling: one statement can never pull a whole table into memory.
pub const MAX_ROW_LIMIT: i64 = 1000;

/// Why a requested row cap was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowLimitError {
    /// An integer outside `1..=MAX_ROW_LIMIT`.
    OutOfRange { requested: i64 },
    /// More digits than an `i64` holds.
    TooLarge,
}

impl RowLimitError {
    /// Stable machine-readable code, so a caller can branch without parsing text.
    pub fn code(&self) -> &'static str {
        match self {
            Self::OutOfRange { .. } | Self::TooLarge => "LIMIT_OUT_OF_RANGE",
        }
    }

    /// User-facing message: `CODE: detail`.
    pub fn message(&self) -> String {
        match self {
            Self::OutOfRange { requested } => format!(
                "{}: LIMIT {requested} is outside 1..={MAX_ROW_LIMIT}",
                self.code()
            ),
            Self::TooLarge => format!(
                "{}: LIMIT is larger than the maximum of {MAX_ROW_LIMIT}",
                self.code()
            ),
        }
    }
}

impl fmt::Display for RowLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for RowLimitError {}

/// Validates a caller-supplied cap. Integers only — never text.
pub fn validate(requested: i64) -> Result<i64, RowLimitError> {
    if (1..=MAX_ROW_LIMIT).contains(&requested) {
        Ok(requested)
    } else {
        Err(RowLimitError::OutOfRange { requested })
    }
}

/// Splits an optional trailing `LIMIT n` from a filter/query argument.
///
/// `"status=active LIMIT 20"` becomes `("status=active", Some(20))`, which is
/// the form `bottemplates/` already writes. Only whitespace-delimited decimal
/// digits count as a number: `"1=1 LIMIT 20; DROP TABLE x"` is returned
/// unchanged and then refused by the filter parser, so the payload never
/// becomes part of a statement. The remainder is trimmed.
pub fn split_trailing_limit(text: &str) -> Result<(&str, Option<i64>), RowLimitError> {
    let end = text.trim_end();
    let Some((head, number)) = end.rsplit_once(char::is_whitespace) else {
        return Ok((text, None));
    };
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
        return Ok((text, None));
    }
    let head = head.trim_end();
    let Some((filter, keyword)) = head.rsplit_once(char::is_whitespace) else {
        return Ok((text, None));
    };
    if !keyword.eq_ignore_ascii_case("limit") {
        return Ok((text, None));
    }
    let requested = match number.parse::<i128>() {
        Ok(value) if value <= i64::MAX as i128 => value as i64,
        _ => return Err(RowLimitError::TooLarge),
    };
    let requested = validate(requested)?;
    Ok((filter.trim_end(), Some(requested)))
}

/// Placeholder of the bound cap in a statement where the filter value already
/// occupies `$1` (or does not, with an empty filter parameter list).
pub fn placeholder(filter_is_bound: bool) -> &'static str {
    if filter_is_bound {
        "$2"
    } else {
        "$1"
    }
}

/// Applies the cap after deserialisation. The statement already carries
/// `LIMIT`, so this only keeps the contract if a query is ever built without
/// it; an already-validated cap makes it a no-op.
pub fn cap_rows<T>(rows: Vec<T>, limit: i64) -> Vec<T> {
    match usize::try_from(limit) {
        Ok(max) => rows.into_iter().take(max).collect(),
        // `validate` refuses non-positive caps before a query runs; an
        // unvalidated caller gets nothing rather than an unbounded read.
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_the_historical_ten() {
        assert_eq!(DEFAULT_ROW_LIMIT, 10);
        assert_eq!(validate(DEFAULT_ROW_LIMIT), Ok(10));
    }

    #[test]
    fn explicit_limits_are_accepted_up_to_the_ceiling() {
        for ok in [1, 20, MAX_ROW_LIMIT] {
            assert_eq!(validate(ok), Ok(ok), "{ok} must be accepted");
        }
    }

    #[test]
    fn invalid_limits_are_refused_with_a_typed_code() {
        for bad in [0, -1, MAX_ROW_LIMIT + 1, i64::MAX] {
            let err = validate(bad).err().unwrap_or(RowLimitError::OutOfRange { requested: 0 });
            assert_eq!(err.code(), "LIMIT_OUT_OF_RANGE");
            assert!(
                err.message().starts_with("LIMIT_OUT_OF_RANGE:"),
                "message must carry its code: {}",
                err.message()
            );
        }
    }

    #[test]
    fn a_trailing_limit_is_split_from_the_filter() {
        assert_eq!(split_trailing_limit("1=1"), Ok(("1=1", None)));
        assert_eq!(
            split_trailing_limit("status=active LIMIT 20"),
            Ok(("status=active", Some(20)))
        );
        assert_eq!(
            split_trailing_limit("1=1   limit   5  "),
            Ok(("1=1", Some(5)))
        );
    }

    #[test]
    fn text_that_only_looks_like_a_limit_is_left_to_the_filter_parser() {
        // No whitespace-separated number: the filter keeps its text, which the
        // filter parser then refuses — nothing is interpolated into SQL.
        for text in [
            "limit=20",
            "1=1 LIMIT 20; DROP TABLE skus",
            "1=1 LIMIT '20'",
            "1=1 LIMIT",
            "1=1 LIMIT 20 extra",
        ] {
            assert_eq!(
                split_trailing_limit(text),
                Ok((text, None)),
                "{text} must not be read as a cap"
            );
        }
    }

    #[test]
    fn an_invalid_trailing_limit_is_refused_with_its_code() {
        for text in ["1=1 LIMIT 0", "1=1 LIMIT 1001"] {
            let err = split_trailing_limit(text)
                .err()
                .unwrap_or(RowLimitError::OutOfRange { requested: 0 });
            assert_eq!(err.code(), "LIMIT_OUT_OF_RANGE", "{text}");
        }
        let too_large = split_trailing_limit("1=1 LIMIT 99999999999999999999999")
            .err()
            .unwrap_or(RowLimitError::OutOfRange { requested: 0 });
        assert_eq!(too_large.code(), "LIMIT_OUT_OF_RANGE");
        assert!(too_large.message().contains("larger than the maximum"));
    }

    #[test]
    fn the_cap_materialises_the_requested_number_of_rows() {
        let twenty_five: Vec<i64> = (1..=25).collect();
        assert_eq!(cap_rows(twenty_five.clone(), 20).len(), 20);
        assert_eq!(cap_rows(twenty_five.clone(), DEFAULT_ROW_LIMIT).len(), 10);
        assert_eq!(cap_rows(twenty_five, 5).len(), 5);
        assert_eq!(cap_rows(vec![1, 2, 3], 20), vec![1, 2, 3]);
    }

    #[test]
    fn the_cap_is_a_placeholder_never_a_literal() {
        assert_eq!(placeholder(true), "$2");
        assert_eq!(placeholder(false), "$1");
    }
}
