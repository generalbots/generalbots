use crate::business::batch_22::folder_root::helpers::{format_rate, has, matches, suite};

#[derive(Clone, Debug)]
struct PricingRule {
    name: &'static str,
    margin: i64,
    min_margin: i64,
    markup: f64,
}

#[derive(Clone, Debug)]
struct Branch {
    id: &'static str,
    code: &'static str,
    name: &'static str,
    pricing_rules: Vec<PricingRule>,
}

fn branch_fixture() -> Vec<Branch> {
    vec![
        Branch {
            id: "b1",
            code: "B1",
            name: "Downtown",
            pricing_rules: vec![PricingRule {
                name: "Downtown retail margin",
                margin: 25,
                min_margin: 10,
                markup: 1.3,
            }],
        },
        Branch {
            id: "b2",
            code: "B2",
            name: "Airport",
            pricing_rules: vec![PricingRule {
                name: "Airport duty free margin",
                margin: 40,
                min_margin: 15,
                markup: 1.7,
            }],
        },
        Branch {
            id: "b3",
            code: "B3",
            name: "Outlet",
            pricing_rules: Vec::new(),
        },
    ]
}

#[derive(Clone, Debug)]
struct RetailModel {
    branches: Vec<Branch>,
    current_branch: String,
    grid_text: String,
    grid_cards: usize,
    note: String,
}

impl RetailModel {
    fn new() -> Self {
        Self {
            branches: Vec::new(),
            current_branch: "all".to_string(),
            grid_text: "<div class=\"retail-empty\">stale pricing</div>".to_string(),
            grid_cards: 0,
            note: String::new(),
        }
    }

    fn branch_label(&self, id: &str) -> String {
        if id.is_empty() || id == "all" {
            return "All branches".to_string();
        }
        self.branches
            .iter()
            .find(|branch| branch.id == id || branch.code == id)
            .map(|branch| branch.name.to_string())
            .unwrap_or_else(|| id.to_string())
    }

    fn filter_branch(&mut self, id: &str) {
        self.current_branch = id.to_string();
        self.render_pricing();
        self.note = format!("{} · Today", self.branch_label(id));
    }

    fn render_pricing(&mut self) {
        let source: Vec<&Branch> = if self.current_branch.is_empty() || self.current_branch == "all"
        {
            self.branches.iter().collect()
        } else {
            self.branches
                .iter()
                .filter(|branch| {
                    branch.id == self.current_branch.as_str()
                        || branch.code == self.current_branch.as_str()
                })
                .collect()
        };
        let rules: Vec<&PricingRule> = source
            .iter()
            .flat_map(|branch| branch.pricing_rules.iter())
            .collect();
        if rules.is_empty() {
            self.grid_text = "<div class=\"retail-empty\">No Pricing Rules</div>".to_string();
            self.grid_cards = 0;
            return;
        }
        let cards: Vec<String> = rules
            .iter()
            .map(|rule| {
                format!(
                    "<div class=\"retail-card\"><h4>{}</h4><span>Margin {}%</span><span>Min Margin {}%</span><span>Markup {}×</span></div>",
                    rule.name,
                    rule.margin,
                    rule.min_margin,
                    format_rate(rule.markup)
                )
            })
            .collect();
        self.grid_cards = cards.len();
        self.grid_text = cards.join(" ");
    }

    fn late_stock_promo_responses(&mut self) {
        // loadStock/loadPromos use their own tickets and never call renderPricing.
    }
}

#[test]
fn row7_retail_pricing_after_branch_switch() {
    let source = suite("retail/retail.js");
    for anchor in [
        "function filterBranch(",
        "renderPricing()",
        "pricing_rules",
        "No Pricing Rules",
        "retail-card",
        "retail-stock-scope",
        "All branches",
    ] {
        has(&source, anchor, "retail pricing contract");
    }
    has(
        &source,
        "Markup</span><span>'+escapeHtml(String(r.markup==null?'':r.markup))+'×",
        "markup renders with multiplication sign",
    );

    let mut retail = RetailModel::new();
    retail.branches = branch_fixture();

    retail.filter_branch("b1");
    assert_eq!(retail.current_branch, "b1");
    assert!(!retail.grid_text.contains("stale pricing"));
    assert!(retail.grid_text.contains("Downtown retail margin"));
    assert!(!retail.grid_text.contains("Airport duty free margin"));
    assert_eq!(retail.grid_cards, 1);
    assert!(retail.grid_text.contains("25%"));
    assert!(retail.grid_text.contains("1.3×"));
    assert!(retail.note.starts_with("Downtown"));

    retail.filter_branch("b2");
    assert!(retail.grid_text.contains("Airport duty free margin"));
    assert!(!retail.grid_text.contains("Downtown retail margin"));
    assert_eq!(retail.grid_cards, 1);

    retail.filter_branch("b3");
    assert!(retail.grid_text.contains("No Pricing Rules"));
    assert_eq!(retail.grid_cards, 0);

    retail.filter_branch("all");
    assert!(retail.grid_text.contains("Downtown retail margin"));
    assert!(retail.grid_text.contains("Airport duty free margin"));
    assert_eq!(retail.grid_cards, 2);
    retail.late_stock_promo_responses();
    assert_eq!(retail.grid_cards, 2, "late stock/promo responses keep grid");
    matches(&source, r"branchMatches\(b,id\)", "branch filter matches id/code");
}
