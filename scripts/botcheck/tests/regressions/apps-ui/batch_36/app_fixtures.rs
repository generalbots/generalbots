use super::dom_states::{self, Node, Spec};

pub const DENIED_TEXT: &str =
    "Branch access was denied. The filter stays empty instead of showing every branch.";
pub const RETAIL_EMPTY: &str = "No stock entries for this branch and period.";
pub const PRICING_EMPTY: &str = "No Pricing Rules";
pub const PRICING_DESC: &str = "Configure price tiers and branch-specific pricing";
pub const KYC_DENIED: &str = "KYC data unavailable";
pub const KYC_EMPTY: &str = "No Verifications";

#[derive(Clone, Debug)]
pub struct PricingRule {
    pub name: String,
    pub margin: i64,
    pub min_margin: i64,
    pub markup: f64,
}

#[derive(Clone, Debug)]
pub struct Branch {
    pub id: String,
    pub code: String,
    pub name: String,
    pub pricing_rules: Vec<PricingRule>,
}

impl Branch {
    pub fn new(id: &str, code: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            code: code.to_string(),
            name: name.to_string(),
            pricing_rules: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct StockRow {
    pub sku: String,
    pub product: String,
    pub branch_id: String,
    pub branch_name: String,
    pub available: i64,
    pub min: i64,
}

pub struct Retail {
    pub branches: Vec<Branch>,
    pub current_branch: String,
    pub stock: Vec<StockRow>,
    pub stock_calls: usize,
    pub stock_denied: bool,
    pub stock_error: bool,
    pub stock_host: Node,
    pub pricing_host: Node,
}

impl Retail {
    pub fn new() -> Self {
        Self {
            branches: Vec::new(),
            current_branch: "all".to_string(),
            stock: Vec::new(),
            stock_calls: 0,
            stock_denied: false,
            stock_error: false,
            stock_host: Node::new("tbody"),
            pricing_host: Node::new("div"),
        }
    }

    fn branch_matches(branch: &Branch, value: &str) -> bool {
        !value.is_empty() && value != "all" && (branch.id == value || branch.code == value)
    }

    fn branch_keys(&self, value: &str) -> Option<Vec<String>> {
        if value.is_empty() || value == "all" {
            return None;
        }
        let found = self
            .branches
            .iter()
            .find(|branch| Self::branch_matches(branch, value));
        let mut keys = vec![value.to_string()];
        if let Some(branch) = found {
            keys.push(branch.id.clone());
            keys.push(branch.code.clone());
            keys.push(branch.name.clone());
        }
        keys.retain(|key| !key.is_empty());
        Some(keys)
    }

    fn in_branch(&self, row: &StockRow) -> bool {
        match self.branch_keys(&self.current_branch) {
            None => true,
            Some(keys) => [&row.branch_id, &row.branch_name]
                .iter()
                .any(|value| !value.is_empty() && keys.iter().any(|key| key == *value)),
        }
    }

    pub fn load_stock(&mut self) {
        self.stock_calls += 1;
        dom_states::loading(&mut self.stock_host, "table");
    }

    pub fn finish_load_stock(&mut self) {
        self.stock.clear();
        self.stock_denied = false;
        self.stock_error = false;
        dom_states::empty(&mut self.stock_host, &Spec::new().title(RETAIL_EMPTY));
    }

    pub fn render_stock(&mut self) {
        let filtered: Vec<StockRow> = self
            .stock
            .iter()
            .filter(|row| self.in_branch(row))
            .cloned()
            .collect();
        if filtered.is_empty() {
            if self.stock_denied {
                dom_states::denied(&mut self.stock_host, &Spec::new().title(DENIED_TEXT).retry());
            } else if self.stock_error {
                dom_states::denied(
                    &mut self.stock_host,
                    &Spec::new().title("Something went wrong").retry(),
                );
            } else if !self.current_branch.is_empty() && self.current_branch != "all" {
                dom_states::filtered(&mut self.stock_host, &Spec::new());
            } else {
                dom_states::empty(&mut self.stock_host, &Spec::new().title(RETAIL_EMPTY));
            }
            return;
        }
        dom_states::clear(&mut self.stock_host);
        for row in filtered {
            let mut tr = Node::new("tr");
            tr.set_attr("data-retail-key", &row.sku);
            tr.set_attr("data-retail-sku", &row.sku);
            tr.set_attr("data-retail-product", &row.product);
            tr.set_attr("data-retail-branch", &row.branch_id);
            self.stock_host.push(tr);
        }
    }

    pub fn filter_branch(&mut self, branch: &str) {
        self.current_branch = branch.to_string();
        self.stock_calls += 1;
        dom_states::loading(&mut self.stock_host, "table");
    }

    pub fn render_pricing(&mut self) {
        let source: Vec<&Branch> =
            if self.current_branch.is_empty() || self.current_branch == "all" {
                self.branches.iter().collect()
            } else {
                self.branches
                    .iter()
                    .filter(|branch| {
                        branch.id == self.current_branch || branch.code == self.current_branch
                    })
                    .collect()
            };
        let rules: Vec<&PricingRule> = source
            .iter()
            .flat_map(|branch| branch.pricing_rules.iter())
            .collect();
        if rules.is_empty() {
            dom_states::empty(
                &mut self.pricing_host,
                &Spec::new().title(PRICING_EMPTY).desc(PRICING_DESC),
            );
            return;
        }
        dom_states::clear(&mut self.pricing_host);
        for rule in rules {
            let mut card = Node::with_class("div", "retail-card");
            let mut heading = Node::new("h4");
            heading.text = rule.name.clone();
            card.push(heading);
            self.pricing_host.push(card);
        }
    }
}

pub struct Kyc {
    pub grid: Node,
    pub signatures: Node,
    pub certificates: Node,
    pub verification_calls: usize,
}

impl Kyc {
    pub fn new() -> Self {
        Self {
            grid: Node::new("div"),
            signatures: Node::new("tbody"),
            certificates: Node::new("div"),
            verification_calls: 0,
        }
    }

    pub fn load_verifications(&mut self) {
        self.verification_calls += 1;
        dom_states::loading(&mut self.grid, "cards");
    }

    pub fn finish_empty_verifications(&mut self) {
        dom_states::empty(&mut self.grid, &Spec::new().title(KYC_EMPTY));
    }

    pub fn render_verifications(&mut self, count: usize) {
        if count == 0 {
            dom_states::empty(&mut self.grid, &Spec::new().title(KYC_EMPTY));
            return;
        }
        dom_states::clear(&mut self.grid);
        for _ in 0..count {
            self.grid.push(Node::with_class("div", "kyc-card"));
        }
    }

    pub fn denied_state(&mut self) {
        dom_states::denied(&mut self.grid, &Spec::new().title(KYC_DENIED).retry());
    }

    pub fn load_signatures(&mut self) {
        dom_states::loading(&mut self.signatures, "table");
    }

    pub fn finish_empty_signatures(&mut self) {
        dom_states::empty(
            &mut self.signatures,
            &Spec::new().title("No documents awaiting signature"),
        );
    }

    pub fn load_certificates(&mut self) {
        dom_states::loading(&mut self.certificates, "cards");
    }

    pub fn finish_empty_certificates(&mut self) {
        dom_states::empty(
            &mut self.certificates,
            &Spec::new().title("No digital certificates found"),
        );
    }
}

pub struct Learn {
    pub courses: Node,
    pub certifications: Node,
    pub badges: Node,
    pub course_calls: usize,
}

impl Learn {
    pub fn new() -> Self {
        Self {
            courses: Node::new("div"),
            certifications: Node::new("div"),
            badges: Node::new("div"),
            course_calls: 0,
        }
    }

    pub fn finish_initial(&mut self) {
        dom_states::empty(&mut self.courses, &Spec::new().title("No Courses Available"));
        dom_states::empty(
            &mut self.certifications,
            &Spec::new().title("No Certifications"),
        );
        dom_states::empty(
            &mut self.badges,
            &Spec::new().title("No badges earned yet"),
        );
    }

    pub fn load_courses(&mut self) {
        self.course_calls += 1;
        dom_states::loading(&mut self.courses, "cards");
    }

    pub fn finish_empty_courses(&mut self) {
        dom_states::empty(&mut self.courses, &Spec::new().title("No Courses Available"));
    }

    pub fn finish_courses(&mut self, count: usize) {
        dom_states::clear(&mut self.courses);
        for _ in 0..count {
            self.courses.push(Node::with_class("div", "learn-app-card"));
        }
    }

    pub fn denied_courses(&mut self) {
        dom_states::denied(
            &mut self.courses,
            &Spec::new().title("Learn content unavailable").retry(),
        );
    }
}
