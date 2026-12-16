use super::support::{read, require_absent, require_locale_key, require_match, require_text, suite, LOCALES};
use regex::Regex;
use std::collections::BTreeMap;

const PENDING: &str =
    "Sending the overtime request. Closing this dialog leaves it pending.";
const UNCONFIRMED: &str =
    "Delivery could not be confirmed. Check Overtime before sending again.";
const SENT: &str = "Overtime request sent.";
const NEW_KEYS: [&str; 4] = [
    "timeclock-overtime-close-pending",
    "timeclock-overtime-sent-for",
    "timeclock-overtime-refused-for",
    "timeclock-overtime-unconfirmed-for",
];

#[derive(Clone, Debug)]
struct SentRequest {
    session: u32,
    revision: u32,
    snapshot: String,
    employee: String,
    date: String,
}

struct OvertimeModel {
    pending: Option<String>,
    unconfirmed: Option<String>,
    session: u32,
    revision: u32,
    fields: BTreeMap<String, String>,
    modal_hidden: bool,
    draft_status: String,
    background: String,
    main_status: String,
    resets: usize,
    triggers: usize,
    requests: Vec<SentRequest>,
}

impl OvertimeModel {
    fn new() -> Self {
        let mut fields = BTreeMap::new();
        fields.insert("employee_id".to_string(), String::new());
        fields.insert("date".to_string(), String::new());
        fields.insert("hours".to_string(), "1".to_string());
        fields.insert("reason".to_string(), String::new());
        Self {
            pending: None,
            unconfirmed: None,
            session: 0,
            revision: 0,
            fields,
            modal_hidden: true,
            draft_status: String::new(),
            background: String::new(),
            main_status: String::new(),
            resets: 0,
            triggers: 0,
            requests: Vec::new(),
        }
    }

    fn open(&mut self) {
        self.session += 1;
        self.modal_hidden = false;
        self.draft_status = if self.pending.is_some() {
            PENDING.to_string()
        } else {
            String::new()
        };
    }

    fn cancel(&mut self) {
        self.session += 1;
        self.modal_hidden = true;
        if self.pending.is_some() {
            self.main_status =
                "An overtime request is still being sent. Closing only hid the form.".to_string();
        }
    }

    fn fill(&mut self, values: &[(&str, &str)]) {
        for (name, value) in values {
            self.fields.insert((*name).to_string(), (*value).to_string());
        }
        self.revision += 1;
    }

    fn field(&self, name: &str) -> String {
        self.fields.get(name).cloned().unwrap_or_default()
    }

    fn snapshot(&self) -> Result<String, String> {
        serde_json::to_string(&self.fields).map_err(|error| error.to_string())
    }

    fn owns(&self, sent: &SentRequest) -> bool {
        sent.session == self.session
            && sent.revision == self.revision
            && self.snapshot().map(|value| value == sent.snapshot).unwrap_or(false)
    }

    fn submit(&mut self) -> Result<Option<usize>, String> {
        if self.pending.is_some() {
            self.draft_status = PENDING.to_string();
            return Ok(None);
        }
        let snapshot = self.snapshot()?;
        if self.unconfirmed.as_deref() == Some(snapshot.as_str()) {
            self.draft_status = UNCONFIRMED.to_string();
            return Ok(None);
        }
        let sent = SentRequest {
            session: self.session,
            revision: self.revision,
            snapshot: snapshot.clone(),
            employee: self.field("employee_id"),
            date: self.field("date"),
        };
        self.pending = Some(snapshot);
        self.draft_status = PENDING.to_string();
        self.requests.push(sent);
        Ok(Some(self.requests.len() - 1))
    }

    fn resolve_request(&mut self, index: usize, outcome: &str) -> Result<(), String> {
        let sent = match self.requests.get(index) {
            Some(value) => value.clone(),
            None => return Err(format!("missing request {index}")),
        };
        let current = self.owns(&sent);
        let stale_pending = self.draft_status == PENDING;
        match outcome {
            "success" => {
                self.unconfirmed = None;
                if current {
                    self.modal_hidden = true;
                    self.session += 1;
                    self.resets += 1;
                    for value in self.fields.values_mut() {
                        value.clear();
                    }
                    self.main_status = SENT.to_string();
                    self.draft_status.clear();
                } else {
                    self.background = format!(
                        "Overtime request sent for {} on {}.",
                        sent.employee, sent.date
                    );
                    if stale_pending {
                        self.draft_status.clear();
                    }
                }
                self.triggers += 1;
            }
            "refused" => {
                if current {
                    self.draft_status =
                        "Could not send the request: employee is inactive".to_string();
                } else {
                    self.background = format!(
                        "The overtime request for {} on {} was refused.",
                        sent.employee, sent.date
                    );
                    if stale_pending {
                        self.draft_status.clear();
                    }
                }
            }
            "unconfirmed" => {
                self.unconfirmed = Some(sent.snapshot.clone());
                if current {
                    self.draft_status = UNCONFIRMED.to_string();
                } else {
                    self.background = format!(
                        "Delivery for {} on {} could not be confirmed. Check Overtime.",
                        sent.employee, sent.date
                    );
                    if stale_pending {
                        self.draft_status.clear();
                    }
                }
            }
            other => return Err(format!("unknown outcome {other}")),
        }
        if self.pending.as_deref() == Some(sent.snapshot.as_str()) {
            self.pending = None;
        }
        Ok(())
    }
}

#[test]
fn another_draft_keeps_its_fields() -> Result<(), String> {
    let mut app = OvertimeModel::new();
    app.open();
    assert!(!app.modal_hidden, "Request Overtime opens the dialog");
    app.fill(&[
        ("employee_id", "employee-a"),
        ("date", "2026-08-10"),
        ("reason", "First request"),
    ]);
    let first = app.submit()?;
    assert_eq!(first, Some(0), "employee A posts one request");
    assert_eq!(app.requests.len(), 1, "employee A posts one request");
    assert_eq!(app.requests[0].employee, "employee-a");

    app.cancel();
    assert!(app.modal_hidden, "Cancel closes the dialog");
    assert!(
        app.main_status.contains("still being sent"),
        "closing a pending form explains that only the form is hidden"
    );
    assert!(
        app.main_status.contains("Closing only hid the form"),
        "closing a pending form explains that only the form is hidden"
    );

    app.open();
    assert!(!app.modal_hidden, "a fresh dialog opens while A is pending");
    assert!(
        app.draft_status.contains("Sending the overtime request"),
        "the reopened dialog shows that a request is still pending"
    );
    app.fill(&[
        ("employee_id", "employee-b"),
        ("date", "2026-08-11"),
        ("reason", "Second request"),
    ]);
    assert_eq!(
        app.submit()?,
        None,
        "B is not posted while A is still pending"
    );
    assert_eq!(app.requests.len(), 1, "B is not posted while A is still pending");

    app.resolve_request(0, "success")?;
    assert_eq!(app.requests.len(), 1, "A's confirmation sends nothing for B");
    assert!(!app.modal_hidden, "A's confirmation leaves B's dialog open");
    assert_eq!(app.field("employee_id"), "employee-b");
    assert_eq!(app.field("date"), "2026-08-11");
    assert_eq!(app.field("hours"), "1");
    assert_eq!(app.field("reason"), "Second request");
    assert_eq!(app.resets, 0, "B's draft is never reset");
    assert!(app.background.contains("employee-a"), "the background confirmation names A");
    assert!(
        app.background.contains("2026-08-10"),
        "the background confirmation carries A's date"
    );
    assert!(!app.background.contains("employee-b"));
    assert_eq!(app.draft_status, "", "A's answer clears only the stale pending note");
    assert!(app.triggers >= 1, "the overtime list is refreshed");

    assert_eq!(app.submit()?, Some(1), "B can be sent once A has settled");
    assert_eq!(app.requests.len(), 2);
    assert_eq!(app.requests[1].employee, "employee-b");
    app.resolve_request(1, "success")?;
    assert!(app.modal_hidden, "B's own unchanged draft closes on success");
    assert_eq!(app.resets, 1, "B's own success resets B's form");
    assert_eq!(app.main_status, SENT);
    Ok(())
}

#[test]
fn editing_an_open_draft_is_preserved() -> Result<(), String> {
    let mut app = OvertimeModel::new();
    app.open();
    app.fill(&[
        ("employee_id", "employee-c"),
        ("date", "2026-08-12"),
        ("reason", "Original reason"),
    ]);
    assert_eq!(app.submit()?, Some(0));
    app.fill(&[("reason", "Edited while pending")]);
    app.resolve_request(0, "success")?;
    assert!(!app.modal_hidden, "an edited draft stays open");
    assert_eq!(
        app.field("reason"),
        "Edited while pending",
        "the edit survives the earlier answer"
    );
    assert_eq!(app.resets, 0, "the edited draft is not reset");
    assert!(app.background.contains("employee-c"));
    assert!(app.background.contains("2026-08-12"));
    Ok(())
}

#[test]
fn refusal_targets_the_older_draft() -> Result<(), String> {
    let mut app = OvertimeModel::new();
    app.open();
    app.fill(&[
        ("employee_id", "employee-d"),
        ("date", "2026-08-13"),
        ("reason", "Draft D"),
    ]);
    assert_eq!(app.submit()?, Some(0));
    app.cancel();
    app.open();
    app.fill(&[
        ("employee_id", "employee-e"),
        ("date", "2026-08-14"),
        ("reason", "Draft E"),
    ]);
    app.resolve_request(0, "refused")?;
    assert!(!app.modal_hidden, "a refusal for D leaves E's dialog open");
    assert_eq!(app.field("employee_id"), "employee-e", "E stays selected");
    assert_eq!(app.field("reason"), "Draft E", "E keeps its reason");
    assert!(app.background.contains("employee-d"), "the refusal names its employee");
    assert!(app.background.contains("2026-08-13"), "the refusal carries its date");
    assert!(app.background.contains("refused"));
    assert_eq!(app.draft_status, "");
    assert_eq!(app.resets, 0);
    Ok(())
}

#[test]
fn unconfirmed_delivery_targets_the_older_draft() -> Result<(), String> {
    let mut app = OvertimeModel::new();
    app.open();
    app.fill(&[
        ("employee_id", "employee-f"),
        ("date", "2026-08-15"),
        ("reason", "Draft F"),
    ]);
    assert_eq!(app.submit()?, Some(0));
    app.cancel();
    app.open();
    app.fill(&[
        ("employee_id", "employee-g"),
        ("date", "2026-08-16"),
        ("reason", "Draft G"),
    ]);
    app.resolve_request(0, "unconfirmed")?;
    assert!(!app.modal_hidden, "an unknown delivery leaves G's dialog open");
    assert_eq!(app.field("reason"), "Draft G");
    assert!(app.background.contains("employee-f"));
    assert!(app.background.contains("2026-08-15"));
    assert!(app.background.contains("could not be confirmed"));
    assert_eq!(app.resets, 0);
    Ok(())
}

#[test]
fn same_draft_refusal_stays_inline() -> Result<(), String> {
    let mut app = OvertimeModel::new();
    app.open();
    app.fill(&[
        ("employee_id", "employee-h"),
        ("date", "2026-08-17"),
        ("reason", "Draft H"),
    ]);
    assert_eq!(app.submit()?, Some(0));
    app.resolve_request(0, "refused")?;
    assert!(!app.modal_hidden, "a refusal keeps the unchanged draft open");
    assert!(app.draft_status.contains("Could not send the request:"));
    assert!(app.draft_status.contains("employee is inactive"));
    assert_eq!(app.field("reason"), "Draft H");
    assert_eq!(app.resets, 0);
    Ok(())
}

#[test]
fn catalogs_carry_the_background_copy() -> Result<(), String> {
    let js = suite("timeclock/timeclock.js")?;
    let html = suite("timeclock/timeclock.html")?;
    for key in NEW_KEYS {
        require_text(&js, key, "timeclock.js uses the background key")?;
        require_locale_key("botlib/locales/{locale}/timeclock.ftl", key)?;
        for locale in LOCALES {
            let catalog = read(&format!("botlib/locales/{locale}/timeclock.ftl"))?;
            let prefix = format!("{key} = ");
            let line = catalog
                .split('\n')
                .find(|entry| entry.starts_with(&prefix));
            let line = match line {
                Some(value) => value,
                None => return Err(format!("{locale} catalog carries {key}")),
            };
            let copy = line[prefix.len()..].trim();
            assert!(!copy.is_empty(), "{locale} catalog has copy for {key}");
        }
    }
    require_text(&html, "id=\"tc-ot-background\"", "markup exposes background status")?;
    require_match(
        &html,
        r#"id="tc-ot-background"[^>]*role="status"[^>]*aria-live="polite""#,
        "the background status is a live region",
    )?;
    require_text(&html, "id=\"tc-ot-status\"", "markup keeps the draft status")?;
    require_absent(&js, r"alert\(", "feedback never uses a blocking alert")?;
    // The shipped source keeps the session/revision ownership model ported here.
    require_text(&js, "overtimeSession", "timeclock owns dialog sessions")?;
    require_text(&js, "overtimeRevision", "timeclock owns form revisions")?;
    require_text(&js, "overtimeFormOwns", "timeclock checks form ownership")?;
    let re = Regex::new(r"overtimeFormOwns").map_err(|error| error.to_string())?;
    assert!(re.is_match(&js));
    Ok(())
}
