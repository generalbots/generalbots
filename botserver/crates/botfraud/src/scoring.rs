pub fn rule_score(severity: &str) -> i32 {
    match severity {
        "critical" => 40,
        "high" => 25,
        "medium" => 15,
        "low" => 5,
        _ => 10,
    }
}

/// Score added by a velocity breach.
pub const VELOCITY_WEIGHT: i32 = 30;

/// Accumulates the signals of one assessment into the clamped 0..=100 score
/// the classifier consumes.
///
/// A blocklist hit is absolute: it sets the score to 100 regardless of the rule
/// weights, so no combination of rules can outvote a blocked identifier.
pub fn accumulate(rule_scores: &[i32], blocked: bool, velocity: bool) -> i32 {
    let mut total: i32 = rule_scores.iter().sum();
    if blocked {
        total = 100;
    }
    if velocity {
        total += VELOCITY_WEIGHT;
    }
    total.clamp(0, 100)
}

pub fn classify(score: i32, blocked: bool) -> (String, String) {
    if blocked || score >= 80 {
        ("critical".into(), "block".into())
    } else if score >= 60 {
        ("high".into(), "review".into())
    } else if score >= 30 {
        ("medium".into(), "flag".into())
    } else {
        ("low".into(), "allow".into())
    }
}

/// Applies explicit rule actions after score classification.
///
/// A `block` rule is authoritative; a `review` rule raises an allow/flag to
/// review; a `flag` rule raises a plain allow to flag. It never downgrades a
/// higher score decision (a critical score stays block).
pub fn apply_rule_actions(
    mut risk_level: String,
    mut action_taken: String,
    actions: &[String],
) -> (String, String) {
    if actions.iter().any(|action| action == "block") && action_taken != "block" {
        return ("critical".into(), "block".into());
    }
    if actions.iter().any(|action| action == "review")
        && (action_taken == "allow" || action_taken == "flag")
    {
        if risk_level == "low" || risk_level == "medium" {
            risk_level = "high".into();
        }
        action_taken = "review".into();
    } else if actions.iter().any(|action| action == "flag") && action_taken == "allow" {
        if risk_level == "low" {
            risk_level = "medium".into();
        }
        action_taken = "flag".into();
    }
    (risk_level, action_taken)
}

#[cfg(test)]
mod scoring_tests {
    use super::*;

    #[test]
    fn each_severity_has_its_weight() {
        assert_eq!(rule_score("critical"), 40);
        assert_eq!(rule_score("high"), 25);
        assert_eq!(rule_score("medium"), 15);
        assert_eq!(rule_score("low"), 5);
        // An unknown severity must not be free: it scores the default.
        assert_eq!(rule_score("invented"), 10);
        assert_eq!(rule_score(""), 10);
    }

    #[test]
    fn scores_escalate_through_the_four_levels() {
        assert_eq!(classify(0, false), ("low".into(), "allow".into()));
        assert_eq!(classify(29, false), ("low".into(), "allow".into()));
        assert_eq!(classify(30, false), ("medium".into(), "flag".into()));
        assert_eq!(classify(59, false), ("medium".into(), "flag".into()));
        assert_eq!(classify(60, false), ("high".into(), "review".into()));
        assert_eq!(classify(79, false), ("high".into(), "review".into()));
        assert_eq!(classify(80, false), ("critical".into(), "block".into()));
        assert_eq!(classify(100, false), ("critical".into(), "block".into()));
    }

    #[test]
    fn a_blocked_decision_is_always_critical() {
        // Even a low score is critical when something else forced the block.
        assert_eq!(classify(0, true), ("critical".into(), "block".into()));
        assert_eq!(classify(5, true), ("critical".into(), "block".into()));
    }

    #[test]
    fn explicit_rule_actions_escalate_without_downgrading() {
        assert_eq!(
            apply_rule_actions("low".into(), "allow".into(), &["flag".into()]),
            ("medium".into(), "flag".into())
        );
        assert_eq!(
            apply_rule_actions("medium".into(), "flag".into(), &["review".into()]),
            ("high".into(), "review".into())
        );
        assert_eq!(
            apply_rule_actions("low".into(), "allow".into(), &["block".into()]),
            ("critical".into(), "block".into())
        );
        assert_eq!(
            apply_rule_actions("critical".into(), "block".into(), &["flag".into()]),
            ("critical".into(), "block".into())
        );
    }
}

#[cfg(test)]
#[path = "scoring_aggregate_tests.rs"]
mod aggregate_tests;
