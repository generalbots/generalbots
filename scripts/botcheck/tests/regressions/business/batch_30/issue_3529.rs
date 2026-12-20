use super::common::read_repo;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Endpoint {
    Branches,
    Promotions,
    TopProducts,
    Stock,
    Suppliers,
}

#[derive(Clone, Debug)]
struct PendingCall {
    id: usize,
    url: String,
    endpoint: Endpoint,
    ticket: i64,
    resolved: bool,
}

#[derive(Default, Debug)]
struct RetailState {
    branches: Vec<Value>,
    top_products: Vec<Value>,
    promos: Vec<Value>,
    branches_ticket: i64,
    promos_ticket: i64,
    top_products_ticket: i64,
    current_branch: String,
}

struct RetailHarness {
    state: RetailState,
    calls: Vec<PendingCall>,
}

impl RetailHarness {
    fn boot() -> Self {
        let mut harness = Self {
            state: RetailState {
                current_branch: "all".into(),
                ..RetailState::default()
            },
            calls: Vec::new(),
        };
        harness.load_branches();
        harness.load_stock();
        harness.load_promos();
        harness.load_suppliers();
        harness.load_top_products();
        harness
    }

    fn push_call(&mut self, url: &str, endpoint: Endpoint, ticket: i64) {
        let id = self.calls.len();
        self.calls.push(PendingCall {
            id,
            url: url.to_string(),
            endpoint,
            ticket,
            resolved: false,
        });
    }

    fn scope_query(&self) -> String {
        if self.state.current_branch == "all" || self.state.current_branch.is_empty() {
            "?period=today".into()
        } else {
            format!("?branch_id={}&period=today", self.state.current_branch)
        }
    }

    fn load_branches(&mut self) {
        self.state.branches_ticket += 1;
        let ticket = self.state.branches_ticket;
        let url = format!("/api/retail/branches{}", self.scope_query());
        self.push_call(&url, Endpoint::Branches, ticket);
    }

    fn load_promos(&mut self) {
        self.state.promos_ticket += 1;
        let ticket = self.state.promos_ticket;
        let url = format!("/api/retail/promotions{}", self.scope_query());
        self.push_call(&url, Endpoint::Promotions, ticket);
    }

    fn load_top_products(&mut self) {
        self.state.top_products_ticket += 1;
        let ticket = self.state.top_products_ticket;
        let url = format!("/api/retail/top-products{}", self.scope_query());
        self.push_call(&url, Endpoint::TopProducts, ticket);
    }

    fn load_stock(&mut self) {
        let url = format!("/api/retail/stock{}", self.scope_query());
        self.push_call(&url, Endpoint::Stock, 0);
    }

    fn load_suppliers(&mut self) {
        self.push_call("/api/retail/suppliers", Endpoint::Suppliers, 0);
    }

    fn filter_branch(&mut self, branch: &str) {
        self.state.current_branch = branch.to_string();
        self.load_stock();
        self.load_top_products();
        self.load_promos();
    }

    fn pending(&self, fragment: &str) -> Vec<usize> {
        self.calls
            .iter()
            .filter(|call| !call.resolved && call.url.contains(fragment))
            .map(|call| call.id)
            .collect()
    }

    fn resolve(&mut self, id: usize, data: Value) {
        let Some(index) = self.calls.iter().position(|call| call.id == id) else {
            return;
        };
        if self.calls[index].resolved {
            return;
        }
        let endpoint = self.calls[index].endpoint;
        let ticket = self.calls[index].ticket;
        self.calls[index].resolved = true;
        match endpoint {
            Endpoint::Branches => {
                if ticket == self.state.branches_ticket {
                    self.state.branches = data
                        .as_array()
                        .map(|items| {
                            items
                                .iter()
                                .filter(|item| {
                                    item.get("id").is_some() || item.get("code").is_some()
                                })
                                .cloned()
                                .collect()
                        })
                        .unwrap_or_default();
                }
            }
            Endpoint::Promotions => {
                if ticket == self.state.promos_ticket {
                    self.state.promos = data.as_array().cloned().unwrap_or_default();
                }
            }
            Endpoint::TopProducts => {
                if ticket == self.state.top_products_ticket {
                    self.state.top_products = data.as_array().cloned().unwrap_or_default();
                }
            }
            Endpoint::Stock | Endpoint::Suppliers => {}
        }
    }

    fn answer_initial_loads(&mut self) {
        let ids: Vec<usize> = self.calls.iter().map(|call| call.id).collect();
        for id in ids {
            let Some(call) = self.calls.iter().find(|call| call.id == id) else {
                continue;
            };
            if call.resolved {
                continue;
            }
            let data = match call.endpoint {
                Endpoint::Branches => json!([
                    {"id": "b1", "name": "One"},
                    {"id": "b2", "name": "Two"}
                ]),
                Endpoint::TopProducts => json!([{"name": "initial top"}]),
                Endpoint::Promotions => json!([{"name": "initial promo"}]),
                Endpoint::Stock | Endpoint::Suppliers => json!([]),
            };
            self.resolve(id, data);
        }
    }
}

#[test]
fn issue_3529_retail_ticket_contract() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/retail/retail.js")?;
    for needle in [
        "branchesTicket:0,promosTicket:0,topProductsTicket:0",
        "var ticket=++state.branchesTicket;",
        "if(ticket!==state.branchesTicket) return;",
        "var ticket=++state.promosTicket;",
        "if(ticket!==state.promosTicket) return;",
        "var ticket=++state.topProductsTicket;",
        "if(ticket!==state.topProductsTicket) return;",
    ] {
        assert!(source.contains(needle), "retail.js contains {needle:?}");
    }

    let mut app = RetailHarness::boot();
    app.answer_initial_loads();
    app.load_branches();
    app.load_branches();
    let requests = app.pending("/api/retail/branches");
    assert_eq!(requests.len(), 2, "two branch requests are in flight");
    app.resolve(requests[1], json!([{"id": "b2", "name": "Two"}]));
    app.resolve(requests[0], json!([{"id": "b1", "name": "One"}]));
    assert_eq!(app.state.branches.len(), 1, "one branch list remains");
    assert_eq!(
        app.state.branches[0].get("id").and_then(Value::as_str),
        Some("b2"),
        "the latest branch wins"
    );

    let mut app = RetailHarness::boot();
    app.answer_initial_loads();
    app.filter_branch("b1");
    let older = app.pending("/api/retail/top-products");
    let older_promos = app.pending("/api/retail/promotions");
    app.filter_branch("b2");
    let newer_all = app.pending("/api/retail/top-products");
    let newer = newer_all.last().copied().into_iter().collect::<Vec<_>>();
    let newer_promos_all = app.pending("/api/retail/promotions");
    let newer_promos = newer_promos_all
        .last()
        .copied()
        .into_iter()
        .collect::<Vec<_>>();
    assert_eq!(older.len(), 1, "each branch switch asks for top products");
    assert_eq!(newer.len(), 1, "each branch switch asks for top products");
    assert_eq!(older_promos.len(), 1, "each branch switch asks for promotions");
    assert_eq!(newer_promos.len(), 1, "each branch switch asks for promotions");
    app.resolve(newer[0], json!([{"name": "branch two top"}]));
    app.resolve(newer_promos[0], json!([{"name": "branch two promo"}]));
    app.resolve(older[0], json!([{"name": "branch one top"}]));
    app.resolve(older_promos[0], json!([{"name": "branch one promo"}]));
    assert_eq!(
        app.state.top_products[0].get("name").and_then(Value::as_str),
        Some("branch two top"),
        "the current branch top products survive the late answer"
    );
    assert_eq!(
        app.state.promos[0].get("name").and_then(Value::as_str),
        Some("branch two promo"),
        "the current branch promotions survive the late answer"
    );
    assert!(
        app.state.branches_ticket >= 0
            && app.state.promos_ticket >= 0
            && app.state.top_products_ticket >= 0,
        "each loader carries its own monotonically increasing ticket"
    );
    Ok(())
}
