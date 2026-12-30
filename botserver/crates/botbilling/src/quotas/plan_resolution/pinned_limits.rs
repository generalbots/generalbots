//! Branch settings may tighten a contract but cannot increase its pinned limits.
use crate::{quotas::QuotaLimits, LimitValue};

pub(super) fn restrict(limits: &mut QuotaLimits, pin: &QuotaLimits) {
    use LimitValue::{Limited, Unlimited};
    fn cap(value: LimitValue, bound: LimitValue) -> LimitValue {
        match (value, bound) {
            (Limited(a), Limited(b)) => Limited(a.min(b)),
            (Unlimited, b) => b,
            (a, Unlimited) => a,
        }
    }
    limits.messages_per_day = cap(limits.messages_per_day, pin.messages_per_day);
    limits.storage_bytes = cap(limits.storage_bytes, pin.storage_bytes);
    limits.api_calls_per_day = cap(limits.api_calls_per_day, pin.api_calls_per_day);
    limits.bots = cap(limits.bots, pin.bots);
    limits.users = cap(limits.users, pin.users);
    limits.kb_documents = cap(limits.kb_documents, pin.kb_documents);
    limits.apps = cap(limits.apps, pin.apps);
    limits.emails_per_day = cap(limits.emails_per_day, pin.emails_per_day);
    limits.builds_per_day = cap(limits.builds_per_day, pin.builds_per_day);
    limits.uploads_per_hour = cap(limits.uploads_per_hour, pin.uploads_per_hour);
}

#[cfg(test)]
mod tests {
    use super::*;
    use LimitValue::{Limited, Unlimited};

    #[test]
    fn branch_settings_can_only_tighten_pinned_limits() {
        let pin = QuotaLimits {
            messages_per_day: Limited(10),
            storage_bytes: Limited(1024),
            api_calls_per_day: Unlimited,
            bots: Limited(2),
            users: Limited(3),
            kb_documents: Limited(0),
            apps: Limited(1),
            emails_per_day: Limited(50),
            builds_per_day: Limited(2),
            uploads_per_hour: Limited(7),
        };
        let mut limits = QuotaLimits {
            messages_per_day: Unlimited,
            storage_bytes: Limited(2048),
            api_calls_per_day: Limited(9),
            bots: Limited(1),
            users: Limited(0),
            kb_documents: Unlimited,
            apps: Unlimited,
            emails_per_day: Unlimited,
            builds_per_day: Limited(8),
            uploads_per_hour: Limited(8),
        };
        restrict(&mut limits, &pin);
        assert_eq!(limits.messages_per_day, Limited(10));
        assert_eq!(limits.storage_bytes, Limited(1024));
        assert_eq!(limits.api_calls_per_day, Limited(9));
        assert_eq!(limits.bots, Limited(1));
        assert_eq!(limits.users, Limited(0));
        assert_eq!(limits.kb_documents, Limited(0));
        assert_eq!(limits.apps, Limited(1));
        assert_eq!(limits.emails_per_day, Limited(50));
        assert_eq!(limits.builds_per_day, Limited(2));
        assert_eq!(limits.uploads_per_hour, Limited(7));
    }
}
