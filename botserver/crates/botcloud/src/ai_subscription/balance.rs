//! A hold reduces availability immediately, but is usage only after settlement.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct IncludedBalance {
    pub used: i64,
    pub available: i64,
}

pub(crate) fn included_balance(
    limit: i64,
    consumed: i64,
    remaining: i64,
) -> IncludedBalance {
    let limit = limit.max(0);
    let used = consumed.clamp(0, limit);
    IncludedBalance {
        used,
        available: remaining.clamp(0, limit - used),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_stream_count_holds_credit_without_reporting_usage() {
        let held = included_balance(100, 20, 50);
        assert_eq!(held.used, 20);
        assert_eq!(held.available, 50);
        assert_eq!(100 - held.used - held.available, 30);
        let partial = included_balance(100, 32, 68);
        assert_eq!(partial.used, 32);
        assert_eq!(partial.available, 68);
        assert_eq!(included_balance(100, 20, 80).used, 20);
    }

    #[test]
    fn final_unit_on_hold_is_neither_spent_nor_available() {
        assert_eq!(included_balance(1, 0, 0), IncludedBalance { used: 0, available: 0 });
        assert_eq!(included_balance(1, 1, 0), IncludedBalance { used: 1, available: 0 });
    }
}
