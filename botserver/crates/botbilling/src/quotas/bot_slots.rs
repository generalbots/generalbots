//! Bot-count allowance shared by Cloud bot creation (#4232).
//!
//! Pure arithmetic so the "existing + pending reservations" rule can be tested
//! independently from the SQL transaction that serializes reservations for a
//! subscription.

use crate::LimitValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotSlotAllowance {
    pub limit: Option<u64>,
    pub used: u64,
    pub pending: u64,
    pub remaining: Option<u64>,
    pub at_limit: bool,
}

/// Evaluates whether one more bot slot is available when `used` committed bots
/// and `pending` reserved jobs already exist. Unlimited plans always allow.
pub fn evaluate_bot_slots(limit: LimitValue, used: u64, pending: u64) -> BotSlotAllowance {
    let occupied = used.saturating_add(pending);
    match limit {
        LimitValue::Unlimited => BotSlotAllowance {
            limit: None,
            used,
            pending,
            remaining: None,
            at_limit: false,
        },
        LimitValue::Limited(max) => {
            let remaining = max.saturating_sub(occupied);
            BotSlotAllowance {
                limit: Some(max),
                used,
                pending,
                remaining: Some(remaining),
                at_limit: occupied >= max,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::evaluate_bot_slots;
    use crate::LimitValue;

    #[test]
    fn last_free_slot_is_available_until_pending_work_counts() {
        let empty = evaluate_bot_slots(LimitValue::Limited(1), 0, 0);
        assert!(!empty.at_limit);
        assert_eq!(empty.remaining, Some(1));

        let filled = evaluate_bot_slots(LimitValue::Limited(1), 0, 1);
        assert!(filled.at_limit);
        assert_eq!(filled.remaining, Some(0));
        assert_eq!(filled.pending, 1);
    }

    #[test]
    fn pooled_usage_over_limit_never_underflows() {
        let over = evaluate_bot_slots(LimitValue::Limited(5), 7, 2);
        assert!(over.at_limit);
        assert_eq!(over.remaining, Some(0));
        assert_eq!(over.used, 7);
        assert_eq!(over.pending, 2);
    }

    #[test]
    fn unlimited_never_blocks() {
        let value = evaluate_bot_slots(LimitValue::Unlimited, 99, 99);
        assert!(!value.at_limit);
        assert_eq!(value.limit, None);
        assert_eq!(value.remaining, None);
    }
}
