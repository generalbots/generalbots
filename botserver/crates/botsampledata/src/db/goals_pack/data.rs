//! The shipped pack data (#3229): units, objectives, key results and template.
//!
//! Plain data with a single constructor, so a test can clone the pack, break one
//! field and prove the rules refuse it.

use super::*;

fn unit(slug: &str, name: &str, kind: &str, parent: Option<&str>) -> PackUnit {
    PackUnit {
        slug: slug.to_string(),
        name: name.to_string(),
        kind: kind.to_string(),
        parent: parent.map(str::to_string),
    }
}

fn key_result(
    title: &str,
    description: &str,
    metric_type: &str,
    start_value: f64,
    target_value: f64,
    current_value: f64,
    unit: &str,
    weight: f64,
    scoring_type: &str,
    cadence: Cadence,
) -> PackKeyResult {
    PackKeyResult {
        title: title.to_string(),
        description: format!("{description} Updated {}.", cadence.human()),
        metric_type: metric_type.to_string(),
        start_value,
        target_value,
        current_value,
        unit: unit.to_string(),
        weight,
        scoring_type: scoring_type.to_string(),
        cadence,
    }
}

/// The shipped pack. Order matters: an objective aligns only to one that comes
/// before it, which is also the order the seed writes.
pub(crate) fn clothing_retailer_pack() -> GoalPack {
    let sell_through_title = "Sell through 80% of the summer collection before end of season";
    GoalPack {
        name: "Clothing retailer: summer collection".to_string(),
        company: unit("sample-retailer", "Sample Retailer", "company", None),
        departments: vec![
            unit(
                "retail-operations",
                "Retail Operations",
                "department",
                Some("sample-retailer"),
            ),
            unit(
                "marketing",
                "Marketing",
                "department",
                Some("sample-retailer"),
            ),
        ],
        teams: vec![
            unit(
                "store-replenishment",
                "Store Replenishment",
                "team",
                Some("retail-operations"),
            ),
            unit(
                "lifecycle-campaigns",
                "Lifecycle Campaigns",
                "team",
                Some("marketing"),
            ),
        ],
        objectives: vec![
            PackObjective {
                focus: Focus::SellThrough,
                title: sell_through_title.to_string(),
                description: "Move the seasonal buy without giving it away: sell-through, \
                    full-price units and cover days are read from the POS sales feed."
                    .to_string(),
                level: "company".to_string(),
                department: None,
                team: None,
                parent: None,
                visibility: "organization".to_string(),
                tags: vec!["retail".into(), "sell-through".into(), "summer".into()],
                key_results: vec![
                    key_result(
                        "Summer collection sell-through",
                        "Share of the summer buy sold at any price.",
                        "percentage",
                        0.0,
                        80.0,
                        42.0,
                        "%",
                        2.0,
                        "percentage",
                        Cadence::WeeklyMonday,
                    ),
                    key_result(
                        "Full-price units sold",
                        "Pairs sold at full price; markdown sales do not count. \
                         The shipped season has 436 of its 1,202 pairs at full price.",
                        "number",
                        0.0,
                        900.0,
                        436.0,
                        "units",
                        1.0,
                        "linear",
                        Cadence::WeeklyMonday,
                    ),
                    key_result(
                        "Stock cover days on the summer buy",
                        "Days of cover left at the current sales rate: 697 pairs on hand \
                         at 505 sold over 42 days.",
                        "number",
                        60.0,
                        30.0,
                        58.0,
                        "days",
                        1.0,
                        "inverse",
                        Cadence::WeeklyMonday,
                    ),
                ],
            },
            PackObjective {
                focus: Focus::Restock,
                title: "Zero stock-outs on the top-20 SKUs".to_string(),
                description: "Keep the twenty best sellers available in every size while the \
                    season runs; the low-stock monitor opens a restock task and messages the \
                    store owner on a miss."
                    .to_string(),
                level: "department".to_string(),
                department: Some("retail-operations".to_string()),
                team: None,
                parent: Some(sell_through_title.to_string()),
                visibility: "team".to_string(),
                tags: vec!["retail".into(), "inventory".into(), "restock".into()],
                key_results: vec![
                    key_result(
                        "Stock-out hours on the top-20 SKUs",
                        "Hours the top-20 SKUs spent at zero on hand.",
                        "number",
                        48.0,
                        0.0,
                        3.5,
                        "hours",
                        2.0,
                        "inverse",
                        Cadence::Daily,
                    ),
                    key_result(
                        "Replenishment lead time",
                        "Days from a low-stock alert to stock on the shelf.",
                        "number",
                        12.0,
                        5.0,
                        8.0,
                        "days",
                        1.0,
                        "inverse",
                        Cadence::WeeklyFriday,
                    ),
                    key_result(
                        "Low-stock alerts resolved same day",
                        "Share of low-stock alerts closed the day they opened. The \
                         season starts with no alerts, so the first monitor run writes 0.",
                        "percentage",
                        0.0,
                        100.0,
                        0.0,
                        "%",
                        1.0,
                        "percentage",
                        Cadence::Daily,
                    ),
                ],
            },
            PackObjective {
                focus: Focus::CampaignReach,
                title: "Reach 25,000 shoppers with the summer WhatsApp campaign".to_string(),
                description: "Put the summer collection in front of the audience on WhatsApp and \
                    social; posts are drafted by the automation and published only after a human \
                    approves them."
                    .to_string(),
                level: "team".to_string(),
                department: Some("marketing".to_string()),
                team: Some("lifecycle-campaigns".to_string()),
                parent: Some(sell_through_title.to_string()),
                visibility: "team".to_string(),
                tags: vec!["retail".into(), "campaign".into(), "whatsapp".into()],
                key_results: vec![
                    key_result(
                        "Campaign reach",
                        "Unique shoppers who opened at least one campaign message.",
                        "number",
                        0.0,
                        25_000.0,
                        14_200.0,
                        "shoppers",
                        2.0,
                        "linear",
                        Cadence::WeeklyFriday,
                    ),
                    key_result(
                        "WhatsApp response rate",
                        "Replies per delivered campaign message.",
                        "percentage",
                        0.0,
                        18.0,
                        11.0,
                        "%",
                        1.0,
                        "percentage",
                        Cadence::WeeklyFriday,
                    ),
                    key_result(
                        "Approved campaign posts",
                        "Social and WhatsApp posts approved and scheduled for the \
                         season. Drafts start unapproved, so this reads 0 until a human approves.",
                        "number",
                        0.0,
                        12.0,
                        0.0,
                        "posts",
                        1.0,
                        "linear",
                        Cadence::WeeklyFriday,
                    ),
                ],
            },
        ],
        template: PackTemplate {
            name: "Clothing retailer: sell-through season".to_string(),
            description: "One season, one sell-through target: rate, full-price units and \
                cover days. Apply it to start a fresh season with the same shape."
                .to_string(),
            category: "retail".to_string(),
            period_kind: "quarter".to_string(),
            tags: vec!["retail".into(), "sell-through".into(), "season".into()],
            objective_title: "Sell through the summer collection".to_string(),
            objective_description: "Set the season's sell-through target and the units and \
                cover days that carry it."
                .to_string(),
            key_results: vec![
                key_result(
                    "Sell-through rate",
                    "Share of the seasonal buy sold at any price.",
                    "percentage",
                    0.0,
                    80.0,
                    0.0,
                    "%",
                    2.0,
                    "percentage",
                    Cadence::WeeklyMonday,
                ),
                key_result(
                    "Units sold at full price",
                    "Pairs sold at full price; markdown sales do not count.",
                    "number",
                    0.0,
                    900.0,
                    0.0,
                    "units",
                    1.0,
                    "linear",
                    Cadence::WeeklyMonday,
                ),
                key_result(
                    "Stock cover days",
                    "Days of cover left at the current sales rate.",
                    "number",
                    60.0,
                    30.0,
                    60.0,
                    "days",
                    1.0,
                    "inverse",
                    Cadence::WeeklyMonday,
                ),
            ],
        },
    }
}
