//! Balanced closing ledger export (CSV and minimal PDF) for #4234.

use super::ledger::ReconciliationReport;
use super::model::{minor_to_decimal, SellerLedgerKind, SIGN_CONVENTION};

fn csv_cell(raw: &str) -> String {
    if raw.contains(',') || raw.contains('"') || raw.contains('\n') || raw.contains('\r') {
        format!("\"{}\"", raw.replace('"', "\"\""))
    } else {
        raw.to_string()
    }
}

fn kind_label(kind: SellerLedgerKind) -> &'static str {
    match kind {
        SellerLedgerKind::Invoice => "invoice",
        SellerLedgerKind::Credit => "credit",
        SellerLedgerKind::Payment => "payment",
        SellerLedgerKind::ReturnedPayment => "returned_payment",
    }
}

pub fn render_csv(report: &ReconciliationReport) -> String {
    let from = report
        .from
        .map(|value| value.to_rfc3339())
        .unwrap_or_default();
    let to = report
        .to
        .map(|value| value.to_rfc3339())
        .unwrap_or_default();
    let mut out = String::from(
        "record_type,branch_id,org_id,currency,period_from,period_to,opening,invoiced,credits,\
payments,returned_payments,closing,balanced,invoice_count,credit_count,payment_count,\
refund_count,unmatched_count,kind,reference,amount,sign_convention\n",
    );
    for summary in &report.currencies {
        let cells = [
            "summary".to_string(),
            summary.branch_id.to_string(),
            summary.org_id.to_string(),
            summary.currency.clone(),
            from.clone(),
            to.clone(),
            minor_to_decimal(summary.opening_minor),
            minor_to_decimal(summary.invoiced_minor),
            minor_to_decimal(summary.credits_minor),
            minor_to_decimal(summary.payments_minor),
            minor_to_decimal(summary.returned_payments_minor),
            minor_to_decimal(summary.closing_minor),
            summary.balanced().to_string(),
            summary.invoice_count.to_string(),
            summary.credit_count.to_string(),
            summary.payment_count.to_string(),
            summary.refund_count.to_string(),
            summary.unmatched_event_count.to_string(),
            String::new(),
            String::new(),
            String::new(),
            SIGN_CONVENTION.to_string(),
        ];
        out.push_str(
            &cells
                .iter()
                .map(|cell| csv_cell(cell))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    for entry in &report.entries {
        let cells = [
            "entry".to_string(),
            entry.branch_id.to_string(),
            entry.org_id.to_string(),
            entry.currency.clone(),
            from.clone(),
            to.clone(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            entry.matched.to_string(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            kind_label(entry.kind).to_string(),
            entry.reference.clone(),
            minor_to_decimal(entry.amount_minor),
            String::new(),
        ];
        out.push_str(
            &cells
                .iter()
                .map(|cell| csv_cell(cell))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    out
}

fn pdf_escape(raw: &str) -> String {
    let mut escaped = String::new();
    for character in raw.chars() {
        match character {
            '(' => escaped.push_str("\\("),
            ')' => escaped.push_str("\\)"),
            '\\' => escaped.push_str("\\\\"),
            '\n' | '\r' => escaped.push(' '),
            c if c.is_ascii() => escaped.push(c),
            _ => escaped.push('?'),
        }
    }
    escaped
}

pub fn render_ledger_pdf(report: &ReconciliationReport) -> Vec<u8> {
    let mut lines: Vec<String> = Vec::new();
    lines.push("Seller reconciliation ledger".to_string());
    lines.push(format!("Seller branch: {}", report.branch_id));
    lines.push(format!("Seller org: {}", report.org_id));
    lines.push(format!(
        "Period: {} .. {}",
        report
            .from
            .map(|value| value.to_rfc3339())
            .unwrap_or_else(|| "open".to_string()),
        report
            .to
            .map(|value| value.to_rfc3339())
            .unwrap_or_else(|| "open".to_string())
    ));
    if report.currencies.is_empty() {
        lines.push("No seller ledger rows in this period.".to_string());
    }
    // Four complete currency blocks fit below the repeated seller header
    // on a Letter page at 14pt leading. Keep empty reports printable too.
    let header = lines;
    let page_count = report.currencies.len().div_ceil(4).max(1);
    let kids = (0..page_count)
        .map(|page| format!("{} 0 R", 4 + 2 * page))
        .collect::<Vec<_>>()
        .join(" ");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {page_count} >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_string(),
    ];
    for page in 0..page_count {
        let mut lines = header.clone();
        let summaries = &report.currencies[page * 4..report.currencies.len().min(page * 4 + 4)];
        for summary in summaries {
            lines.push(String::new());
            lines.push(format!("Currency: {}", summary.currency));
            lines.push(format!(
                "Opening: {}",
                minor_to_decimal(summary.opening_minor)
            ));
            lines.push(format!(
                "Invoices: {} ({})",
                minor_to_decimal(summary.invoiced_minor),
                summary.invoice_count
            ));
            lines.push(format!(
                "Credits: {} ({})",
                minor_to_decimal(summary.credits_minor),
                summary.credit_count
            ));
            lines.push(format!(
                "Payments: {} ({})",
                minor_to_decimal(summary.payments_minor),
                summary.payment_count
            ));
            lines.push(format!(
                "Returned payments: {} ({})",
                minor_to_decimal(summary.returned_payments_minor),
                summary.refund_count
            ));
            lines.push(format!(
                "Closing: {}",
                minor_to_decimal(summary.closing_minor)
            ));
            lines.push(format!(
                "Balanced: {}",
                if summary.balanced() { "yes" } else { "no" }
            ));
            lines.push(format!(
                "Unmatched events: {}",
                summary.unmatched_event_count
            ));
            lines.push(format!("Sign convention: {SIGN_CONVENTION}"));
        }
        let mut content = String::from("BT\n/F1 10 Tf\n40 750 Td\n14 TL\n");
        for line in &lines {
            content.push('(');
            content.push_str(&pdf_escape(line));
            content.push_str(") Tj T*\n");
        }
        content.push_str("ET\n");
        let stream_id = objects.len() + 2;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
/Contents {stream_id} 0 R /Resources << /Font << /F1 3 0 R >> >> >>"
        ));
        objects.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ));
    }

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets: Vec<usize> = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", index + 1, body));
    }
    let xref_offset = pdf.len();
    pdf.push_str(&format!("xref\n0 {}\n", objects.len() + 1));
    pdf.push_str("0000000000 65535 f \n");
    for offset in offsets {
        pdf.push_str(&format!("{offset:010} 00000 n \n"));
    }
    pdf.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        objects.len() + 1
    ));
    pdf.into_bytes()
}
