use super::support::url_encode;

pub const CURSOR: &str = "2024-01-15T10:30:00.123456Z:8e9d3f37-6d9f-4f2f-9d0d-9e7b46c1a5aa";

#[derive(Clone, Debug, Default)]
struct MailState {
    q: String,
    from: String,
    folder: String,
    account: String,
    unread_only: bool,
    has_attachment: bool,
    date_from: String,
    date_to: String,
}

impl MailState {
    fn fixture() -> Self {
        Self {
            q: "invoice".to_string(),
            from: "ana@example.invalid".to_string(),
            folder: "inbox".to_string(),
            account: "11111111-1111-1111-1111-111111111111".to_string(),
            unread_only: true,
            has_attachment: true,
            date_from: "2024-01-15".to_string(),
            date_to: String::new(),
        }
    }

    fn has_criteria(&self) -> bool {
        !self.q.is_empty()
            || !self.from.is_empty()
            || self.unread_only
            || self.has_attachment
            || !self.date_from.is_empty()
            || !self.date_to.is_empty()
    }

    fn params(&self, cursor: Option<&str>) -> String {
        let mut pairs: Vec<(String, String)> = Vec::new();
        if !self.q.is_empty() {
            pairs.push(("q".into(), self.q.clone()));
        }
        if !self.from.is_empty() {
            pairs.push(("from".into(), self.from.clone()));
        }
        if !self.folder.is_empty() {
            pairs.push(("folder".into(), self.folder.clone()));
        }
        if !self.account.is_empty() {
            pairs.push(("account".into(), self.account.clone()));
        }
        if self.unread_only {
            pairs.push(("unread_only".into(), "true".into()));
        }
        if self.has_attachment {
            pairs.push(("has_attachment".into(), "true".into()));
        }
        if !self.date_from.is_empty() {
            pairs.push(("date_from".into(), self.date_from.clone()));
        }
        if !self.date_to.is_empty() {
            pairs.push(("date_to".into(), self.date_to.clone()));
        }
        pairs.push(("limit".into(), "50".into()));
        if let Some(value) = cursor {
            pairs.push(("cursor".into(), value.to_string()));
        }
        pairs
            .into_iter()
            .map(|(key, value)| format!("{}={}", url_encode(&key), url_encode(&value)))
            .collect::<Vec<_>>()
            .join("&")
    }
}

#[derive(Clone, Debug)]
pub struct Call {
    pub id: usize,
    pub url: String,
}

#[derive(Clone, Debug)]
pub struct Status {
    pub role: String,
    pub aria_live: String,
    pub class_name: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Footer {
    pub attached: bool,
    pub aria_busy: String,
    pub button_disabled: bool,
    pub button_text: String,
    pub button_cursor: String,
    pub status: Option<Status>,
}

#[derive(Clone, Debug)]
struct Continuation {
    id: usize,
    cursor: String,
    key: String,
    footer: usize,
    settled: bool,
    cancelled: bool,
}

pub struct MailSearch {
    state: MailState,
    rows: Vec<String>,
    footers: Vec<Footer>,
    pub results_footers: Vec<usize>,
    pub calls: Vec<Call>,
    continuation: Option<Continuation>,
    seq: usize,
}

impl MailSearch {
    pub fn boot() -> Self {
        let mut app = Self {
            state: MailState::default(),
            rows: Vec::new(),
            footers: Vec::new(),
            results_footers: Vec::new(),
            calls: Vec::new(),
            continuation: None,
            seq: 0,
        };
        app.state = MailState::fixture();
        app.search("invoice");
        app.calls.clear();
        app.seed_page_one();
        app
    }

    fn seed_page_one(&mut self) {
        for index in 0..50 {
            self.rows.push(format!("page 1 row {index}"));
        }
        self.footers.push(Footer {
            attached: true,
            aria_busy: "false".to_string(),
            button_disabled: false,
            button_text: "Load more".to_string(),
            button_cursor: CURSOR.to_string(),
            status: None,
        });
        self.results_footers.push(0);
    }

    pub fn add_five_rows_and_next_footer(&mut self) {
        for index in 0..5 {
            self.rows.push(format!("page 2 row {index}"));
        }
        self.footers.push(Footer {
            attached: true,
            aria_busy: "false".to_string(),
            button_disabled: false,
            button_text: "Load more".to_string(),
            button_cursor: "next-cursor".to_string(),
            status: None,
        });
        self.results_footers.push(1);
    }

    pub fn clear_results(&mut self) {
        self.rows.clear();
        self.results_footers.clear();
        for footer in &mut self.footers {
            footer.attached = false;
        }
    }

    pub fn count_items(&self) -> usize {
        self.rows.len()
    }

    fn query_key(&self) -> String {
        self.state.params(None)
    }

    fn is_current_search(&self, key: &str) -> bool {
        self.state.has_criteria() && self.query_key() == key
    }

    fn set_loading(&mut self, footer_index: usize) {
        let footer = &mut self.footers[footer_index];
        footer.aria_busy = "true".to_string();
        footer.button_disabled = true;
        footer.button_text = "Load more".to_string();
        footer.status = Some(Status {
            role: "status".to_string(),
            aria_live: "polite".to_string(),
            class_name: "search-more-status mail-status".to_string(),
            text: "Loading emails…".to_string(),
        });
    }

    fn set_retry(&mut self, footer_index: usize) {
        let footer = &mut self.footers[footer_index];
        footer.aria_busy = "false".to_string();
        footer.button_disabled = false;
        footer.button_text = "Retry".to_string();
        footer.status = Some(Status {
            role: "status".to_string(),
            aria_live: "polite".to_string(),
            class_name: "search-more-status mail-status is-error".to_string(),
            text: "There was an error. Please try again later.".to_string(),
        });
    }

    fn remove_footer(&mut self, footer_index: usize) {
        if footer_index < self.footers.len() {
            self.footers[footer_index].attached = false;
        }
        self.results_footers.retain(|index| *index != footer_index);
    }

    fn cancel_continuation(&mut self) {
        if let Some(record) = self.continuation.as_mut() {
            record.settled = true;
            record.cancelled = true;
        }
        self.continuation = None;
    }

    pub fn search(&mut self, query: &str) {
        self.state.q = query.to_string();
        self.cancel_continuation();
        let url = format!("/api/ui/email/search-all?{}", self.state.params(None));
        self.calls.push(Call { id: 0, url });
    }

    pub fn load_more(&mut self, cursor: &str) -> bool {
        if cursor.is_empty() || !self.state.has_criteria() {
            return false;
        }
        let key = self.query_key();
        let footer_index = match self.results_footers.first().copied() {
            Some(index) if self.footers[index].attached => index,
            _ => return false,
        };
        if let Some(active) = &self.continuation {
            if !active.settled {
                if active.cursor == cursor && active.key == key {
                    return false;
                }
                self.cancel_continuation();
            }
        }
        self.seq += 1;
        let id = self.seq;
        let record = Continuation {
            id,
            cursor: cursor.to_string(),
            key,
            footer: footer_index,
            settled: false,
            cancelled: false,
        };
        self.continuation = Some(record);
        self.set_loading(footer_index);
        let url = format!("/api/ui/email/search-all?{}", self.state.params(Some(cursor)));
        self.calls.push(Call { id, url });
        true
    }

    fn finish_continuation(&mut self, record_id: usize, failed: bool) {
        let (settled, cancelled, footer_index, key) = match self
            .continuation
            .as_ref()
            .filter(|record| record.id == record_id)
        {
            Some(record) => (
                record.settled,
                record.cancelled,
                record.footer,
                record.key.clone(),
            ),
            None => return,
        };
        if settled || cancelled {
            return;
        }
        if let Some(record) = self.continuation.as_mut() {
            record.settled = true;
        }
        self.continuation = None;
        if !failed {
            self.remove_footer(footer_index);
            return;
        }
        if !self.is_current_search(&key) {
            return;
        }
        if footer_index >= self.footers.len() || !self.footers[footer_index].attached {
            return;
        }
        self.set_retry(footer_index);
    }

    pub fn emit_failure(&mut self, call_index: usize, event_name: &str) {
        let record_id = self.calls[call_index].id;
        if record_id == 0 || event_name == "htmx:beforeSwap" {
            return;
        }
        self.finish_continuation(record_id, true);
    }

    pub fn succeed_call(&mut self, call_index: usize) {
        let record_id = self.calls[call_index].id;
        if record_id == 0 {
            return;
        }
        // htmx:beforeSwap removes the old footer only after a successful swap.
        let footer_index = self
            .continuation
            .as_ref()
            .filter(|record| record.id == record_id && !record.settled && !record.cancelled)
            .map(|record| record.footer);
        if let Some(index) = footer_index {
            self.remove_footer(index);
        }
        // htmx:afterRequest(successful=true) settles and detaches the record.
        let should_settle = self
            .continuation
            .as_ref()
            .map(|record| record.id == record_id && !record.settled && !record.cancelled)
            .unwrap_or(false);
        if should_settle {
            if let Some(record) = self.continuation.as_mut() {
                record.settled = true;
            }
            self.continuation = None;
        }
    }

    pub fn status_of(&self, footer_index: usize) -> Option<&Status> {
        self.footers
            .get(footer_index)
            .and_then(|footer| footer.status.as_ref())
    }

    pub fn footer(&self, index: usize) -> &Footer {
        &self.footers[index]
    }
}
