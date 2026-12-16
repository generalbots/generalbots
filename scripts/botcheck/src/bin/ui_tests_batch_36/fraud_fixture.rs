use super::dom_states::{self, Node, Spec};

#[derive(Clone, Debug)]
pub struct Transaction {
    pub id: String,
    pub status: String,
    pub amount: i64,
}

#[derive(Clone, Debug)]
pub struct FraudEvent {
    pub id: String,
    pub risk_score: Option<i64>,
    pub action_taken: Option<String>,
    pub triggered_rules: Vec<String>,
}

pub struct Fraud {
    pub transactions_host: Node,
    pub rules_host: Node,
    pub blocklist_host: Node,
    pub reports_host: Node,
    pub queue_host: Node,
    pub queue_count: Node,
    pub transactions: Vec<Transaction>,
    pub filter_value: String,
    pub table_calls: usize,
    pub event_calls: usize,
}

impl Fraud {
    pub fn new() -> Self {
        Self {
            transactions_host: Node::new("div"),
            rules_host: Node::new("div"),
            blocklist_host: Node::new("div"),
            reports_host: Node::new("div"),
            queue_host: Node::new("div"),
            queue_count: Node::new("div"),
            transactions: Vec::new(),
            filter_value: String::new(),
            table_calls: 0,
            event_calls: 0,
        }
    }

    pub fn finish_initial_empty(&mut self) {
        dom_states::empty(
            &mut self.transactions_host,
            &Spec::new().title("No transactions found"),
        );
        dom_states::empty(&mut self.rules_host, &Spec::new().title("No rules configured"));
        dom_states::empty(
            &mut self.blocklist_host,
            &Spec::new().title("Blocklist is empty"),
        );
        dom_states::empty(
            &mut self.reports_host,
            &Spec::new().title("No reports generated"),
        );
        dom_states::empty(
            &mut self.queue_host,
            &Spec::new().title("No flagged transactions."),
        );
    }

    pub fn render_transactions(&mut self, data: &[Transaction]) {
        if data.is_empty() {
            if !self.filter_value.is_empty() && !self.transactions.is_empty() {
                dom_states::filtered(&mut self.transactions_host, &Spec::new());
            } else {
                dom_states::empty(
                    &mut self.transactions_host,
                    &Spec::new().title("No transactions found"),
                );
            }
            return;
        }
        dom_states::clear(&mut self.transactions_host);
        let mut table = Node::new("table");
        let mut body = Node::new("tbody");
        for tx in data {
            let mut row = Node::new("tr");
            row.set_attr("data-id", &tx.id);
            row.set_attr("data-status", &tx.status);
            body.push(row);
        }
        table.push(body);
        self.transactions_host.push(table);
    }

    pub fn load_transactions(&mut self) {
        self.table_calls += 1;
        dom_states::loading(&mut self.transactions_host, "table");
    }

    pub fn denied_transactions(&mut self) {
        dom_states::denied(
            &mut self.transactions_host,
            &Spec::new()
                .title("You do not have permission to view this fraud data.")
                .retry(),
        );
    }

    pub fn retry_transactions_loading(&mut self) {
        self.table_calls += 1;
        dom_states::loading(&mut self.transactions_host, "table");
    }

    pub fn apply_filter(&mut self, value: &str) {
        self.filter_value = value.to_string();
        let filtered: Vec<Transaction> = if value.is_empty() {
            self.transactions.clone()
        } else {
            self.transactions
                .iter()
                .filter(|tx| tx.status == value)
                .cloned()
                .collect()
        };
        self.render_transactions(&filtered);
    }

    pub fn clear_filtered_action(&mut self) {
        self.filter_value.clear();
        let all = self.transactions.clone();
        self.render_transactions(&all);
    }

    pub fn render_queue_error(&mut self, error: &str) {
        dom_states::denied(&mut self.queue_host, &Spec::new().title(error).retry());
        if let Some(button) = self.queue_host.find_class_mut("empty-state-action") {
            button.set_attr("data-retry-events", "1");
        }
    }

    pub fn render_queue(&mut self, events: &[FraudEvent]) {
        let filtered: Vec<&FraudEvent> = events
            .iter()
            .filter(|event| {
                event.risk_score.is_some()
                    || event.action_taken.as_deref() == Some("review")
                    || !event.triggered_rules.is_empty()
            })
            .collect();
        if filtered.is_empty() {
            self.queue_count.text = "Nothing awaiting review".to_string();
            dom_states::empty(
                &mut self.queue_host,
                &Spec::new().title("No flagged transactions."),
            );
            return;
        }
        self.queue_count.text = format!("{} awaiting review", filtered.len());
        dom_states::clear(&mut self.queue_host);
        for event in filtered {
            let mut button = Node::new("button");
            button.set_attr("data-event-id", &event.id);
            self.queue_host.push(button);
        }
    }

    pub fn load_events_error(&mut self) {
        self.event_calls += 1;
        self.render_queue_error(
            "Signals are unavailable. Flagged transactions could not be loaded.",
        );
    }

    pub fn retry_events(&mut self, events: &[FraudEvent]) {
        self.event_calls += 1;
        self.render_queue(events);
    }
}
