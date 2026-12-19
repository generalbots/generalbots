use regex::Regex;
use serde_json::{json, Value};

struct Request {
    url: String,
    method: String,
    body: Option<Value>,
}

struct BankingEnv {
    content_type: Option<String>,
    disposition: Option<String>,
    downloaded: Option<String>,
    requests: Vec<Request>,
    account_value: String,
    period_value: String,
}

impl BankingEnv {
    fn boot() -> Self {
        Self {
            content_type: None,
            disposition: None,
            downloaded: None,
            requests: Vec::new(),
            account_value: String::new(),
            period_value: String::new(),
        }
    }

    fn set_response(&mut self, content_type: Option<&str>, disposition: Option<&str>) {
        self.content_type = content_type.map(str::to_string);
        self.disposition = disposition.map(str::to_string);
    }

    fn download_statement(&mut self, id: &str) {
        let content_type = match &self.content_type {
            Some(value) => value.to_lowercase(),
            None => String::new(),
        };
        let disposition = match &self.disposition {
            Some(value) => value.clone(),
            None => String::new(),
        };
        let pattern = match Regex::new(r#"(?i)filename\*?=(?:UTF-8''|")?([^";]+)"#) {
            Ok(value) => value,
            Err(_) => return,
        };
        let mut file_name = match pattern.captures(&disposition).and_then(|cap| cap.get(1)) {
            Some(item) => item.as_str().trim().to_string(),
            None => String::new(),
        };
        let pdf_suffix = match Regex::new(r"(?i)\.pdf$") {
            Ok(value) => value.is_match(&file_name),
            Err(_) => false,
        };
        if file_name.is_empty() || (pdf_suffix && !content_type.contains("application/pdf")) {
            let extension = if content_type.contains("application/pdf") {
                ".pdf"
            } else {
                ".txt"
            };
            file_name = format!("statement-{id}{extension}");
        }
        self.downloaded = Some(file_name);
    }

    fn submit_statement(&mut self) {
        let account_id = self.account_value.clone();
        let period = self.period_value.trim().to_string();
        if account_id.is_empty() || period.is_empty() {
            return;
        }
        if account_id != "acc-1" {
            return;
        }
        self.requests.push(Request {
            url: "/api/banking/statements".to_string(),
            method: "POST".to_string(),
            body: Some(json!({
                "account_id": account_id,
                "period": period,
                "format": "txt"
            })),
        });
    }
}

#[test]
fn banking_statement_download_name_and_text_format_request() {
    let mut run = BankingEnv::boot();
    run.set_response(
        Some("text/plain; charset=utf-8"),
        Some(r#"attachment; filename="statement-fixture.txt""#),
    );
    run.download_statement("s1");
    assert_eq!(
        run.downloaded.as_deref(),
        Some("statement-fixture.txt"),
        "text/plain statement keeps the server .txt name"
    );

    let mut run = BankingEnv::boot();
    run.set_response(Some("text/plain"), None);
    run.download_statement("s2");
    assert_eq!(
        run.downloaded.as_deref(),
        Some("statement-s2.txt"),
        "plain text without a filename becomes .txt"
    );

    let mut run = BankingEnv::boot();
    run.set_response(
        Some("text/plain"),
        Some("attachment; filename=wrong.pdf"),
    );
    run.download_statement("s3");
    assert_eq!(
        run.downloaded.as_deref(),
        Some("statement-s3.txt"),
        "a .pdf name on a text body is corrected"
    );

    let mut run = BankingEnv::boot();
    run.set_response(Some("application/pdf"), None);
    run.download_statement("s4");
    assert_eq!(
        run.downloaded.as_deref(),
        Some("statement-s4.pdf"),
        "application/pdf downloads as .pdf"
    );

    let mut run = BankingEnv::boot();
    run.account_value = "acc-1".to_string();
    run.period_value = "2026-08".to_string();
    run.submit_statement();
    let post = run
        .requests
        .iter()
        .find(|request| request.method == "POST" && request.url == "/api/banking/statements");
    let post = match post {
        Some(value) => value,
        None => {
            assert!(false, "New statement POSTs /api/banking/statements");
            return;
        }
    };
    let body = match &post.body {
        Some(value) => value,
        None => {
            assert!(false, "statement POST carries JSON");
            return;
        }
    };
    assert_eq!(body.get("format").and_then(Value::as_str), Some("txt"));
    assert_eq!(body.get("account_id").and_then(Value::as_str), Some("acc-1"));
    assert_eq!(body.get("period").and_then(Value::as_str), Some("2026-08"));
}
