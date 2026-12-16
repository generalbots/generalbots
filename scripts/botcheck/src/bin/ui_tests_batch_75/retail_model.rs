use crate::support::escape_html;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct StockRow {
    pub sku: String,
    pub product: String,
    pub available: Option<Value>,
    pub min: Option<Value>,
    pub branch_id: String,
    pub branch_name: Option<String>,
}

impl StockRow {
    pub fn new(
        sku: &str,
        product: &str,
        available: Option<Value>,
        min: Option<Value>,
        branch_id: &str,
    ) -> Self {
        Self {
            sku: sku.to_string(),
            product: product.to_string(),
            available,
            min,
            branch_id: branch_id.to_string(),
            branch_name: None,
        }
    }
}

pub fn finite(value: Option<&Value>) -> Option<f64> {
    match value {
        None => None,
        Some(Value::Null) => None,
        Some(Value::String(text)) => {
            if text.is_empty() {
                return None;
            }
            match text.trim().parse::<f64>() {
                Ok(parsed) if parsed.is_finite() => Some(parsed),
                _ => None,
            }
        }
        Some(Value::Number(number)) => match number.as_f64() {
            Some(parsed) if parsed.is_finite() => Some(parsed),
            _ => None,
        },
        Some(Value::Bool(flag)) => Some(if *flag { 1.0 } else { 0.0 }),
        _ => None,
    }
}

pub fn classify_fields(
    available: Option<&Value>,
    min: Option<&Value>,
) -> &'static str {
    let available_value = finite(available);
    let min_value = finite(min);
    match (available_value, min_value) {
        (Some(a), Some(m)) if a <= m => "low",
        (Some(_), Some(_)) => "ok",
        _ => "unknown",
    }
}

pub fn classify(row: &StockRow) -> &'static str {
    classify_fields(row.available.as_ref(), row.min.as_ref())
}

#[derive(Clone, Debug)]
pub struct Assessment {
    pub state: String,
    pub loaded: bool,
    pub total: usize,
    pub low: usize,
    pub unknown: usize,
    pub ok: usize,
}

pub fn stock_assessment(stock: &[StockRow], loaded: bool) -> Assessment {
    let mut assessment = Assessment {
        state: "unloaded".to_string(),
        loaded,
        total: stock.len(),
        low: 0,
        unknown: 0,
        ok: 0,
    };
    if !loaded {
        return assessment;
    }
    if stock.is_empty() {
        assessment.state = "empty".to_string();
        return assessment;
    }
    for row in stock {
        match classify(row) {
            "unknown" => assessment.unknown += 1,
            "low" => assessment.low += 1,
            _ => assessment.ok += 1,
        }
    }
    assessment.state = if assessment.unknown == assessment.total {
        "unmeasurable"
    } else if assessment.low > 0 && assessment.unknown > 0 {
        "mixed"
    } else if assessment.low > 0 {
        "low"
    } else if assessment.unknown > 0 {
        "partial"
    } else {
        "healthy"
    }
    .to_string();
    assessment
}

pub fn low_stock_value(assessment: &Assessment) -> Option<usize> {
    if assessment.state == "unloaded" {
        return None;
    }
    if assessment.unknown > 0 && assessment.low == 0 {
        return None;
    }
    Some(assessment.low)
}

pub fn stat_low_stock(stock: &[StockRow], loaded: bool) -> String {
    let assessment = stock_assessment(stock, loaded);
    match low_stock_value(&assessment) {
        Some(value) => value.to_string(),
        None => "—".to_string(),
    }
}

#[derive(Clone, Debug)]
pub struct Branch {
    pub id: String,
    pub code: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct RetailState {
    pub branches: Vec<Branch>,
    pub current_branch: String,
    pub branch_denied: bool,
    pub stock_error: bool,
    pub stock_loaded: bool,
    pub stock: Vec<StockRow>,
}

impl Default for RetailState {
    fn default() -> Self {
        Self {
            branches: Vec::new(),
            current_branch: "all".to_string(),
            branch_denied: false,
            stock_error: false,
            stock_loaded: false,
            stock: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AlertLink {
    pub sku: String,
    pub branch: String,
}

#[derive(Clone, Debug, Default)]
pub struct DashboardView {
    pub stat_low_stock: String,
    pub alert_text: String,
    pub alert_html: String,
    pub alert_links: Vec<AlertLink>,
}

#[derive(Clone, Debug, Default)]
pub struct RetailModel {
    pub state: RetailState,
    pub dashboard: DashboardView,
}

fn branch_matches(branch: &Branch, value: &str) -> bool {
    branch.id == value || branch.code == value || branch.name == value
}

fn branch_keys(state: &RetailState) -> Option<Vec<String>> {
    let value = state.current_branch.as_str();
    if value.is_empty() || value == "all" {
        return None;
    }
    let mut keys = vec![value.to_string()];
    if let Some(branch) = state.branches.iter().find(|item| branch_matches(item, value)) {
        for candidate in [&branch.id, &branch.code, &branch.name] {
            if !candidate.is_empty() && !keys.contains(candidate) {
                keys.push(candidate.clone());
            }
        }
    }
    Some(keys)
}

fn filtered_stock(state: &RetailState) -> Vec<StockRow> {
    let keys = branch_keys(state);
    state
        .stock
        .iter()
        .filter(|row| match &keys {
            None => true,
            Some(list) => {
                let mut values: Vec<&str> = vec![row.branch_id.as_str()];
                if let Some(name) = &row.branch_name {
                    values.push(name.as_str());
                }
                values
                    .into_iter()
                    .any(|value| !value.is_empty() && list.iter().any(|key| key == value))
            }
        })
        .cloned()
        .collect()
}

fn stock_branch(row: &StockRow) -> String {
    if !row.branch_id.is_empty() {
        row.branch_id.clone()
    } else {
        match &row.branch_name {
            Some(name) => name.clone(),
            None => String::new(),
        }
    }
}

fn stock_row_text(row: &StockRow, kind: &str) -> (String, String) {
    let sku = row.sku.clone();
    let branch = stock_branch(row);
    let branch_name = match &row.branch_name {
        Some(name) if !name.is_empty() => name.clone(),
        _ => branch.clone(),
    };
    let mut subject = if !row.product.is_empty() {
        row.product.clone()
    } else if !row.sku.is_empty() {
        row.sku.clone()
    } else {
        sku.clone()
    };
    if !row.sku.is_empty() {
        subject.push_str(&format!(" ({})", row.sku));
    }
    if !branch_name.is_empty() {
        subject.push_str(&format!(" · {branch_name}"));
    }
    let value = if kind == "unknown" {
        "Reading missing".to_string()
    } else {
        let available_text = match finite(row.available.as_ref()) {
            Some(number) => {
                if (number.fract()).abs() < 1e-9 {
                    format!("{}", number as i64)
                } else {
                    format!("{number}")
                }
            }
            None => String::new(),
        };
        format!("{available_text} left")
    };
    (subject, value)
}

impl RetailModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ready(&mut self, stock: Vec<StockRow>, branch: &str) {
        self.state.branches = vec![
            Branch {
                id: "b1".to_string(),
                code: "B1".to_string(),
                name: "Downtown".to_string(),
            },
            Branch {
                id: "b2".to_string(),
                code: "B2".to_string(),
                name: "Airport".to_string(),
            },
        ];
        self.state.current_branch = if branch.is_empty() {
            "all".to_string()
        } else {
            branch.to_string()
        };
        self.state.branch_denied = false;
        self.state.stock_error = false;
        self.state.stock_loaded = true;
        self.state.stock = stock;
        self.update();
    }

    pub fn update(&mut self) {
        let stock = filtered_stock(&self.state);
        self.dashboard.stat_low_stock = stat_low_stock(&stock, self.state.stock_loaded);
        self.render_dashboard();
    }

    pub fn render_dashboard(&mut self) {
        let stock = filtered_stock(&self.state);
        self.dashboard.alert_links.clear();
        if self.state.branch_denied {
            self.dashboard.alert_text = "Branch access was denied. The filter stays empty instead of showing every branch. Branches are unavailable right now. No branch options are shown.".to_string();
            self.dashboard.alert_html = format!(
                "<div class=\"empty-state gb-states-error\" role=\"alert\"><p>{}</p></div>",
                escape_html(&self.dashboard.alert_text)
            );
            return;
        }
        if self.state.stock_error {
            self.dashboard.alert_text = "Something went wrong This content could not be loaded. Try again. Try again".to_string();
            self.dashboard.alert_html = format!(
                "<div class=\"empty-state gb-states-error\" role=\"alert\"><p>Something went wrong</p><p>This content could not be loaded. Try again.</p><button type=\"button\">Try again</button></div>"
            );
            return;
        }
        let assessment = stock_assessment(&stock, self.state.stock_loaded);
        if assessment.state == "unloaded" {
            self.dashboard.alert_text = "Loading…".to_string();
            self.dashboard.alert_html = "<div class=\"gb-states-loading\" data-gb-states-block=\"loading\" role=\"status\"><span>Loading…</span></div>".to_string();
            return;
        }
        if assessment.state == "empty" {
            self.dashboard.alert_text = "No stock entries for this branch and period.".to_string();
            self.dashboard.alert_html = format!(
                "<div class=\"empty-state gb-states-empty\" role=\"status\"><p>{}</p></div>",
                escape_html(&self.dashboard.alert_text)
            );
            return;
        }
        if assessment.state == "healthy" {
            self.dashboard.alert_text = "All stock OK".to_string();
            self.dashboard.alert_html = format!(
                "<div class=\"empty-state gb-states-empty\" role=\"status\"><p>{}</p></div>",
                escape_html(&self.dashboard.alert_text)
            );
            return;
        }
        let summary = if assessment.unknown == assessment.total {
            "No stock reading could be assessed".to_string()
        } else if assessment.low > 0 && assessment.unknown > 0 {
            format!("{} low · {} unverified", assessment.low, assessment.unknown)
        } else {
            format!("Stock readings to verify: {}", assessment.unknown)
        };
        let lows: Vec<&StockRow> = stock
            .iter()
            .filter(|row| classify(row) == "low")
            .take(5)
            .collect();
        let unknowns: Vec<&StockRow> = stock
            .iter()
            .filter(|row| classify(row) == "unknown")
            .take(5)
            .collect();
        let mut text_parts = vec![summary.clone()];
        let mut html_parts = vec![format!(
            "<div class=\"retail-list-row retail-alert-summary\"><span>{}</span></div>",
            escape_html(&summary)
        )];
        for row in lows.iter().chain(unknowns.iter()) {
            let kind = classify(row);
            let (subject, value) = stock_row_text(row, kind);
            text_parts.push(format!("{subject} {value}"));
            let link = AlertLink {
                sku: row.sku.clone(),
                branch: stock_branch(row),
            };
            self.dashboard.alert_links.push(link);
            html_parts.push(format!(
                "<button type=\"button\" class=\"retail-list-row retail-alert-link\" data-retail-stock-link=\"{}\" data-retail-stock-branch=\"{}\"><span>{}</span><span>{}</span></button>",
                escape_html(&row.sku),
                escape_html(&stock_branch(row)),
                escape_html(&subject),
                escape_html(&value)
            ));
        }
        self.dashboard.alert_text = text_parts.join(" ");
        self.dashboard.alert_html = html_parts.join("");
    }
}
