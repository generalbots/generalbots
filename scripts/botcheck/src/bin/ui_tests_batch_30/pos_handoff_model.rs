//! Pure state model for the #4440 POS handoff regression.

#[derive(Clone, Debug, PartialEq)]
struct Sale {
    reference: String,
    contact: Option<u32>,
    account: Option<u32>,
    branch: u32,
    currency: String,
    method: String,
    lines: Vec<(u32, i64, i64)>,
    total: i64,
    xrm: Option<u32>,
    invoice: Option<u32>,
    payment: Option<u32>,
    status: String,
    pending_step: Option<&'static str>,
    settlement_status: String,
}

#[derive(Clone, Debug, PartialEq)]
struct XrmOrder {
    id: u32,
    contact: Option<u32>,
    account: Option<u32>,
    total: i64,
    currency: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Invoice {
    id: u32,
    customer: Option<u32>,
    lines: Vec<(u32, i64, i64)>,
    total: i64,
    currency: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Receipt {
    id: u32,
    invoice: u32,
    reference: String,
    status: String,
}

#[derive(Default)]
struct Ledger {
    next_id: u32,
    sales: Vec<Sale>,
    xrm_orders: Vec<XrmOrder>,
    invoices: Vec<Invoice>,
    receipts: Vec<Receipt>,
    links: Vec<(u32, u32)>,
    bank_allocations: Vec<u32>,
}

impl Ledger {
    fn id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }

    fn submit(
        &mut self,
        reference: &str,
        branch: u32,
        contact: Option<u32>,
        account: Option<u32>,
        contact_branch_ok: bool,
        lines: Vec<(u32, i64, i64)>,
        tax: i64,
        currency: &str,
        method: &str,
        fail_at: Option<&'static str>,
    ) -> Result<Sale, String> {
        if !contact_branch_ok {
            return Err("customer outside branch".to_string());
        }
        if let Some(existing) = self.sales.iter().find(|sale| sale.reference == reference) {
            if existing.contact != contact || existing.account != account {
                return Err("client_reference rejected for different customer".to_string());
            }
            return self.handoff(reference, fail_at);
        }
        let subtotal: i64 = lines.iter().map(|(_, qty, price)| qty * price).sum();
        let mut sale = Sale {
            reference: reference.to_string(),
            contact,
            account,
            branch,
            currency: currency.to_string(),
            method: method.to_string(),
            lines,
            total: subtotal + tax,
            xrm: None,
            invoice: None,
            payment: None,
            status: "completed".to_string(),
            pending_step: None,
            settlement_status: "method_recorded".to_string(),
        };
        if contact.is_none() && account.is_none() {
            sale.status = "walk_in".to_string();
            self.sales.push(sale.clone());
            return Ok(sale);
        }
        sale.status = "pending".to_string();
        self.sales.push(sale);
        self.handoff(reference, fail_at)
    }

    fn handoff(&mut self, reference: &str, fail_at: Option<&'static str>) -> Result<Sale, String> {
        let index = self
            .sales
            .iter()
            .position(|sale| sale.reference == reference)
            .ok_or_else(|| "sale missing".to_string())?;
        if self.sales[index].status == "completed" {
            return Ok(self.sales[index].clone());
        }
        if let Some(step) = fail_at {
            self.sales[index].status = "pending".to_string();
            self.sales[index].pending_step = Some(step);
            return Ok(self.sales[index].clone());
        }
        let sale = self.sales[index].clone();
        let xrm = match sale.xrm {
            Some(id) => id,
            None => {
                let id = self.id();
                self.xrm_orders.push(XrmOrder {
                    id,
                    contact: sale.contact,
                    account: sale.account,
                    total: sale.total,
                    currency: sale.currency.clone(),
                });
                id
            }
        };
        let invoice = match sale.invoice {
            Some(id) => id,
            None => {
                let id = self.id();
                self.invoices.push(Invoice {
                    id,
                    customer: sale.contact.or(sale.account),
                    lines: sale.lines.clone(),
                    total: sale.total,
                    currency: sale.currency.clone(),
                });
                self.links.push((xrm, id));
                id
            }
        };
        let payment = match sale.payment {
            Some(id) => id,
            None => {
                let id = self.id();
                self.receipts.push(Receipt {
                    id,
                    invoice,
                    reference: format!("pos:{}", sale.reference),
                    status: "recorded".to_string(),
                });
                id
            }
        };
        self.sales[index].xrm = Some(xrm);
        self.sales[index].invoice = Some(invoice);
        self.sales[index].payment = Some(payment);
        self.sales[index].status = "completed".to_string();
        self.sales[index].pending_step = None;
        Ok(self.sales[index].clone())
    }

    fn apply_bank_credit(
        &mut self,
        sale_reference: &str,
        credit_branch: u32,
        source_reference: &str,
    ) -> Result<(), String> {
        let sale = self
            .sales
            .iter()
            .find(|sale| sale.reference == sale_reference)
            .ok_or_else(|| "sale missing".to_string())?
            .clone();
        if sale.branch != credit_branch {
            return Err("differently scoped credit".to_string());
        }
        if sale.invoice.is_none() {
            return Err("no eligible receipt for walk-in".to_string());
        }
        let receipt = self
            .receipts
            .iter()
            .find(|receipt| receipt.reference == source_reference)
            .ok_or_else(|| "receipt missing".to_string())?;
        if !self.bank_allocations.contains(&receipt.id) {
            self.bank_allocations.push(receipt.id);
        }
        if receipt.invoice != sale.invoice.unwrap_or(0) {
            return Err("receipt belongs to another invoice".to_string());
        }
        Ok(())
    }
}

fn line() -> Vec<(u32, i64, i64)> {
    vec![(10, 2, 1250)]
}

#[test]
fn issue_4440_named_sales_walk_in_and_retry_lifecycle() -> Result<(), String> {
    let mut ledger = Ledger::default();
    let first = ledger.submit(
        "ref-a", 7, Some(1), Some(20), true, line(), 0, "BRL", "card", None,
    )?;
    let second = ledger.submit(
        "ref-b", 7, Some(2), Some(21), true, line(), 0, "BRL", "card", None,
    )?;
    let walk_in = ledger.submit(
        "ref-c", 7, None, None, true, line(), 0, "BRL", "cash", None,
    )?;
    assert_eq!(first.total, second.total, "equal-value sales stay comparable");
    assert_ne!(first.xrm, second.xrm, "different customers have distinct XRM orders");
    assert_ne!(first.invoice, second.invoice, "different customers have distinct invoices");
    assert_eq!(
        ledger
            .xrm_orders
            .iter()
            .find(|order| Some(order.id) == first.xrm)
            .and_then(|order| order.contact),
        Some(1)
    );
    assert_eq!(
        ledger
            .xrm_orders
            .iter()
            .find(|order| Some(order.id) == second.xrm)
            .and_then(|order| order.contact),
        Some(2)
    );
    let reopened = ledger
        .invoices
        .iter()
        .find(|invoice| Some(invoice.id) == first.invoice)
        .ok_or_else(|| "invoice missing".to_string())?;
    assert_eq!(reopened.lines, line(), "lines, quantities and prices survive");
    assert_eq!(reopened.currency, "BRL");
    assert_eq!(reopened.customer, Some(1));
    assert_eq!(reopened.total, 2500);
    assert_eq!(first.method, "card");
    assert_eq!(first.settlement_status, "method_recorded");
    let first_xrm = ledger
        .xrm_orders
        .iter()
        .find(|order| Some(order.id) == first.xrm)
        .ok_or_else(|| "xrm order missing".to_string())?;
    assert_eq!(first_xrm.account, Some(20));
    assert_eq!(first_xrm.total, 2500);
    assert_eq!(first_xrm.currency, "BRL");
    assert!(walk_in.xrm.is_none() && walk_in.invoice.is_none() && walk_in.payment.is_none());
    assert_eq!(walk_in.status, "walk_in");

    let repeat = ledger.submit(
        "ref-a", 7, Some(1), Some(20), true, line(), 0, "BRL", "card", None,
    )?;
    assert_eq!(repeat, first, "retry returns the same linked records");
    assert_eq!(ledger.receipts.len(), 2, "retry never replays a receipt");
    assert!(ledger
        .submit("ref-a", 7, Some(2), Some(20), true, line(), 0, "BRL", "card", None)
        .is_err());
    assert!(ledger
        .submit("ref-d", 7, Some(9), None, false, line(), 0, "BRL", "cash", None)
        .is_err());

    let mut interrupted = Ledger::default();
    let pending = interrupted.submit(
        "ref-p",
        7,
        Some(3),
        None,
        true,
        line(),
        75,
        "USD",
        "pix",
        Some("invoice"),
    )?;
    assert_eq!(pending.status, "pending");
    assert_eq!(pending.pending_step, Some("invoice"));
    assert!(pending.invoice.is_none());
    assert_eq!(interrupted.invoices.len(), 0, "rollback leaves no partial invoice");
    assert_eq!(interrupted.receipts.len(), 0, "rollback leaves no partial receipt");
    let recovered = interrupted.submit(
        "ref-p", 7, Some(3), None, true, line(), 75, "USD", "pix", None,
    )?;
    assert_eq!(recovered.status, "completed");
    assert_eq!(interrupted.xrm_orders.len(), 1);
    assert_eq!(interrupted.invoices.len(), 1);
    assert_eq!(interrupted.receipts.len(), 1);
    assert_eq!(interrupted.links.len(), 1);
    assert_eq!(
        interrupted
            .invoices
            .first()
            .map(|invoice| (invoice.total, invoice.currency.clone())),
        Some((2575, "USD".to_string()))
    );

    assert_eq!(
        interrupted.receipts.first().map(|receipt| receipt.status.as_str()),
        Some("recorded")
    );
    let receipt_ref = interrupted
        .receipts
        .first()
        .map(|receipt| receipt.reference.clone())
        .unwrap_or_default();
    let before_sales = interrupted.sales.len();
    let before_receipts = interrupted.receipts.len();
    interrupted.apply_bank_credit("ref-p", 7, &receipt_ref)?;
    assert_eq!(interrupted.sales.len(), before_sales, "bank credit never creates a sale");
    assert_eq!(
        interrupted.receipts.len(),
        before_receipts,
        "bank credit reuses existing receipt evidence"
    );
    interrupted.apply_bank_credit("ref-p", 7, &receipt_ref)?;
    assert_eq!(interrupted.bank_allocations.len(), 1, "credit is allocated once");
    assert!(interrupted.apply_bank_credit("ref-p", 8, &receipt_ref).is_err());
    Ok(())
}
