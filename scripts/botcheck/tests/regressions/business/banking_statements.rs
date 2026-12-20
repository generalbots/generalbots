//! Offline Rust botcheck regression for QA issue #4324.
//!
//! Partial verification of the existing Banking statement handler only:
//! account/date filtering, text-vs-PDF download naming, stale download and
//! submit guards, localized failure messages, and branch-scoped statement
//! contents. Category routing in Integrations is tracked separately in #4385.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn absent(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn banking_statement_filtering_and_download_format_are_honest() {
    let html = read("botui/ui/suite/banking/banking.html");
    let core = read("botui/ui/suite/banking/modules/01_core.js");
    let transactions = read("botui/ui/suite/banking/modules/02_transactions_accounts.js");
    let statements = read("botui/ui/suite/banking/modules/04_pix_statements.js");
    let server = read("botserver/crates/botbanking/src/accounts_pix/default_statement_format.rs");

    // Bounded custom range has actual date inputs and both list and summary
    // consume the same filteredTransactions() result.
    contains(&html, "id=\"bankingDateRange\"", "date range filter");
    contains(&html, "id=\"bankingDateFrom\"", "custom start date input");
    contains(&html, "id=\"bankingDateTo\"", "custom end date input");
    contains(&html, "data-i18n=\"banking-range-custom\"", "localized custom range option");
    contains(&core, "syncTransactionRangeInputs()", "custom range inputs wired");
    contains(&core, "input.hidden = !custom;", "custom inputs visible only for custom range");
    contains(&core, "input.disabled = !custom;", "hidden custom inputs disabled");
    contains(&core, "this._statementDownloadSeq = (this._statementDownloadSeq || 0) + 1;", "account switch invalidates pending download");
    contains(&transactions, "transactionDate(raw)", "date parsing is shared");
    contains(&transactions, "const dateOnly = /^(\\d{4})-(\\d{2})-(\\d{2})$/.exec(text);", "date-only values stay local dates");
    contains(&transactions, "const list = txs || this.filteredTransactions();", "summary uses filtered transactions");
    contains(&transactions, "if (account && String(t.account_id || '') !== account) return false;", "other accounts excluded");
    contains(&transactions, "if (range && !this.transactionInRange(t, range)) return false;", "out-of-range entries excluded");

    // Downloaded extension follows the actual response type AND file content:
    // only a genuine %PDF- document may carry .pdf. Labels stay readable text.
    contains(&statements, "async function statementContentLooksLikePdf(blob)", "PDF signature probe");
    contains(&statements, "head[0] === 0x25 && head[1] === 0x50 && head[2] === 0x44 && head[3] === 0x46 && head[4] === 0x2d", "PDF magic bytes");
    contains(&statements, "const pdf = contentType.includes('application/pdf');", "response type read");
    contains(&statements, "const genuinePdf = pdf && await statementContentLooksLikePdf(blob);", "PDF requires matching bytes");
    contains(&statements, "const extension = genuinePdf ? '.pdf' : '.txt';", "extension follows genuine PDF");
    contains(&statements, "fileName = fileName.replace(/\\.pdf$/i, '.txt');", "text never keeps a PDF extension");
    contains(&statements, ".replace(/^.*[\\\\/]/, '')", "download name drops path segments");
    contains(&statements, "if (seq !== this._statementDownloadSeq) return;", "late download rejected");
    contains(&statements, "if (typeof this.transactionAccount === 'function' && this.transactionAccount() !== account) return;", "account switch drops stale download");
    contains(&statements, "if (seq !== this._statementSubmitSeq) return;", "late statement response rejected");
    contains(&statements, "if (this._statementSubmitting === seq) this._statementSubmitting = null;", "only current submit clears lock");
    contains(&statements, "window.gbT('banking-statement-download-failed'", "localized download failure");
    contains(&statements, "window.gbT('banking-statement-create-failed'", "localized create failure");
    contains(&statements, "window.gbT('banking-statement-generated'", "localized success");
    absent(&statements, "this.toast('Statement generated');", "no hardcoded success toast");
    absent(&statements, "this.toast('Download failed: '", "no hardcoded download toast");

    // Server returns readable UTF-8 text with a matching name and stores the
    // trimmed selected period/account label from the branch-scoped account.
    contains(&server, "let period = req.period.trim().to_string();", "period trimmed before validation");
    contains(&server, ".bind::<diesel::sql_types::Text, _>(&period)", "trimmed period stored");
    contains(&server, "SELECT bank, account_number, balance FROM banking_accounts WHERE id = $1 AND branch_id = $2 LIMIT 1", "account selection branch scoped");
    contains(&server, "FROM banking_statements WHERE id = $1 AND branch_id = $2 LIMIT 1", "download branch scoped");
    contains(&server, "Account: {}\\nPeriod: {}\\nOpening: {}\\nClosing: {}", "download includes account and period");
    contains(&server, "text/plain; charset=utf-8", "plain text response type");
    contains(&server, "attachment; filename=\\\"statement-{}.txt\\\"", "text file name");
    contains(&server, "fn stored_statement_format(format: &str) -> String", "format normalization shared");

    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-app-workflows.ftl"));
        for key in [
            "banking-range-7d =",
            "banking-range-30d =",
            "banking-range-90d =",
            "banking-range-mtd =",
            "banking-range-ytd =",
            "banking-range-custom =",
            "banking-range-from =",
            "banking-range-to =",
            "banking-statement-generated =",
            "banking-statement-create-failed =",
            "banking-statement-download-failed =",
        ] {
            contains(&catalog, key, "locale catalog key");
        }
        contains(&catalog, "banking-statement-create-failed = ", "create failure has value");
        contains(&read(&format!("botlib/locales/{locale}/ui-app-workflows.ftl")), "{error}", "error placeholder retained");
    }
}
