use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub sku: String,
    pub category: String,
    pub price: f64,
    pub currency: String,
    pub unit: String,
}

impl Product {
    fn make(id: &str, price: f64, currency: &str) -> Self {
        Self {
            id: id.to_string(),
            name: format!("Product {id}"),
            sku: format!("sku-{}", id.to_ascii_lowercase()),
            category: "Plans".to_string(),
            price,
            currency: currency.to_string(),
            unit: "month".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PriceRequest {
    pub id: String,
    pub price: f64,
    pub review_token: u32,
    pub edit_token: u32,
    pub finished: bool,
}

pub fn money(value: f64, currency: &str) -> String {
    match currency {
        "BRL" => format!("R$ {:.2}", value),
        "USD" => format!("${:.2}", value),
        other => format!("{other} {:.2}", value),
    }
}

pub struct ProductsApp {
    pub products: BTreeMap<String, Product>,
    pub item_name: String,
    pub status_text: String,
    pub status_tone: String,
    pub apply_text: String,
    pub apply_disabled: bool,
    pub override_value: String,
    pub date_value: String,
    pub focus: String,
    pub errors: Vec<String>,
    pub refreshes: usize,
    pub requests: Vec<PriceRequest>,
    pub pending_saves: BTreeSet<String>,
    pub product_id: Option<String>,
    pub review_token: u32,
    pub edit_token: u32,
    pub edit_pending: Option<f64>,
    pub trigger_focus: String,
    pub panel_hidden: bool,
    pub token_counter: u32,
}

impl ProductsApp {
    pub fn new(prices: [(&str, f64); 2]) -> Self {
        let mut products = BTreeMap::new();
        products.insert(
            "A".to_string(),
            Product::make("A", prices[0].1, "USD"),
        );
        products.insert(
            "B".to_string(),
            Product::make("B", prices[1].1, "BRL"),
        );
        Self {
            products,
            item_name: String::new(),
            status_text: String::new(),
            status_tone: String::new(),
            apply_text: "Apply override".to_string(),
            apply_disabled: false,
            override_value: String::new(),
            date_value: "2026-12-16".to_string(),
            focus: String::new(),
            errors: Vec::new(),
            refreshes: 0,
            requests: Vec::new(),
            pending_saves: BTreeSet::new(),
            product_id: None,
            review_token: 0,
            edit_token: 0,
            edit_pending: None,
            trigger_focus: String::new(),
            panel_hidden: true,
            token_counter: 0,
        }
    }

    fn next_token(&mut self) -> u32 {
        self.token_counter += 1;
        self.token_counter
    }

    pub fn card_price(&self, id: &str) -> String {
        match self.products.get(id) {
            Some(product) => product.price.to_string(),
            None => String::new(),
        }
    }

    pub fn card_price_f64(&self, id: &str) -> f64 {
        match self.products.get(id) {
            Some(product) => product.price,
            None => 0.0,
        }
    }

    pub fn price_text(&self, id: &str) -> String {
        match self.products.get(id) {
            Some(product) => money(product.price, &product.currency),
            None => String::new(),
        }
    }

    pub fn facts_text(&self) -> String {
        let id = match &self.product_id {
            Some(value) => value,
            None => return String::new(),
        };
        match self.products.get(id) {
            Some(product) => format!(
                "SKU {} Category {} Base price {} Currency {} Unit {}",
                product.sku,
                product.category,
                money(product.price, &product.currency),
                product.currency,
                product.unit
            ),
            None => String::new(),
        }
    }

    fn reset_confirmation(&mut self) {
        self.edit_pending = None;
        self.edit_token = self.next_token();
        self.apply_text = "Apply override".to_string();
        self.status_text.clear();
        self.status_tone.clear();
    }

    pub fn open(&mut self, id: &str) {
        let review = match self.products.get(id) {
            Some(product) => product.clone(),
            None => return,
        };
        self.product_id = Some(review.id.clone());
        self.review_token = self.next_token();
        self.trigger_focus = format!("compare:{}", review.id);
        self.reset_confirmation();
        self.apply_disabled = self.pending_saves.contains(&review.id);
        self.item_name = review.name.clone();
        self.date_value = "2026-12-16".to_string();
        self.override_value.clear();
        self.panel_hidden = false;
        self.focus = "close".to_string();
    }

    pub fn close(&mut self) {
        self.panel_hidden = true;
        let trigger = self.trigger_focus.clone();
        self.product_id = None;
        self.reset_confirmation();
        if !trigger.is_empty() {
            self.focus = trigger;
        }
    }

    pub fn draft(&mut self, value: &str) {
        self.override_value = value.to_string();
        self.reset_confirmation();
        self.focus = "override-value".to_string();
    }

    pub fn change_date(&mut self, value: &str) {
        self.date_value = value.to_string();
        self.reset_confirmation();
    }

    pub fn apply(&mut self) {
        let id = match &self.product_id {
            Some(value) => value.clone(),
            None => return,
        };
        if self.pending_saves.contains(&id) {
            return;
        }
        let currency = match self.products.get(&id) {
            Some(product) => product.currency.clone(),
            None => return,
        };
        let parsed = self.override_value.parse::<f64>();
        let value = match parsed {
            Ok(number) if number.is_finite() && number >= 0.0 => number,
            _ => {
                self.status_text = "Enter a valid override price.".to_string();
                self.status_tone = "error".to_string();
                self.focus = "override-value".to_string();
                return;
            }
        };
        if self.edit_pending != Some(value) {
            self.edit_pending = Some(value);
            self.apply_text = "Confirm override".to_string();
            self.status_text = format!(
                "Preview only: {}. Click again to save this as the base price.",
                money(value, &currency)
            );
            self.status_tone = "warn".to_string();
            return;
        }
        self.pending_saves.insert(id.clone());
        self.apply_disabled = true;
        self.status_text = "Saving the override…".to_string();
        self.status_tone.clear();
        self.requests.push(PriceRequest {
            id,
            price: value,
            review_token: self.review_token,
            edit_token: self.edit_token,
            finished: false,
        });
    }

    pub fn request_pairs(&self) -> Vec<(String, f64)> {
        self.requests
            .iter()
            .map(|request| (request.id.clone(), request.price))
            .collect()
    }

    pub fn finish(&mut self, index: usize, status: u16) {
        let request = match self.requests.get(index) {
            Some(value) if !value.finished => value.clone(),
            _ => return,
        };
        if let Some(item) = self.requests.get_mut(index) {
            item.finished = true;
        }
        if status == 200 {
            if let Some(product) = self.products.get_mut(&request.id) {
                product.price = request.price;
            }
            if self.product_id.as_deref() != Some(request.id.as_str()) {
                self.pending_saves.remove(&request.id);
                return;
            }
            let owns_edit = self.review_token == request.review_token
                && self.edit_token == request.edit_token;
            if owns_edit {
                self.override_value.clear();
                self.reset_confirmation();
            }
            if owns_edit {
                self.status_text =
                    "The new base price is saved. The catalog shows the refreshed price."
                        .to_string();
                self.status_tone = "success".to_string();
                self.refreshes += 1;
            }
            self.pending_saves.remove(&request.id);
            if self.product_id.as_deref() == Some(request.id.as_str()) {
                self.apply_disabled = self.pending_saves.contains(&request.id);
            }
        } else {
            self.errors
                .push(format!("price override failed HTTP {status}"));
            if self.product_id.as_deref() == Some(request.id.as_str())
                && self.review_token == request.review_token
                && self.edit_token == request.edit_token
            {
                self.status_text =
                    "The override was not saved. Your edits are still here.".to_string();
                self.status_tone = "error".to_string();
            }
            self.pending_saves.remove(&request.id);
            if self.product_id.as_deref() == Some(request.id.as_str()) {
                self.apply_disabled = self.pending_saves.contains(&request.id);
            }
        }
    }
}
