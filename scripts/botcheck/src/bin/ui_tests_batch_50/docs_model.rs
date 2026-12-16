use super::docs_doc::Match;
pub use super::docs_doc::DocsDoc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    pub doc_id: String,
    pub html: String,
}

#[derive(Clone, Debug)]
pub struct FindSession {
    pub query: String,
    pub match_case: bool,
    pub matches: Vec<Match>,
    pub index: isize,
}

impl FindSession {
    pub fn current(&self) -> Option<Match> {
        if self.index < 0 {
            return None;
        }
        self.matches.get(self.index as usize).cloned()
    }
}

pub struct DocWorld {
    pub doc: DocsDoc,
    pub saves: Vec<Save>,
    pub undo: Vec<DocsDoc>,
    pub read_only: bool,
    pub session: Option<FindSession>,
    pub status: String,
    pub modal_open: bool,
    pub modal_html: String,
    pub output: String,
}

pub const READ_ONLY_STATUS: &str = "Read-only document — search only";

impl DocWorld {
    pub fn new(doc: DocsDoc) -> Self {
        Self {
            doc,
            saves: Vec::new(),
            undo: Vec::new(),
            read_only: false,
            session: None,
            status: String::new(),
            modal_open: false,
            modal_html: String::new(),
            output: String::new(),
        }
    }

    pub fn fixture() -> Self {
        Self::new(DocsDoc::bold_fixture())
    }

    pub fn html(&self) -> String {
        self.doc.inner_html()
    }

    pub fn set_read_only(&mut self, value: bool) {
        self.read_only = value;
    }

    fn save_current(&mut self) {
        self.saves.push(Save {
            doc_id: self.doc.doc_id.clone(),
            html: self.doc.inner_html(),
        });
    }

    fn refresh_session(&mut self, query: &str, match_case: bool) {
        let matches = self.doc.matches(query, match_case);
        let next_index = if matches.is_empty() {
            -1
        } else {
            0
        };
        self.session = Some(FindSession {
            query: query.to_string(),
            match_case,
            matches,
            index: next_index,
        });
    }

    pub fn search(&mut self, query: &str) -> Vec<Match> {
        let match_case = self.session.as_ref().map(|item| item.match_case).unwrap_or(false);
        let matches = self.doc.matches(query, match_case);
        let status = if query.is_empty() {
            String::new()
        } else {
            format!("{} matches", matches.len())
        };
        self.status = status;
        self.session = Some(FindSession {
            query: query.to_string(),
            match_case,
            index: if matches.is_empty() { -1 } else { 0 },
            matches: matches.clone(),
        });
        matches
    }

    pub fn search_with_case(&mut self, query: &str, match_case: bool) -> Vec<Match> {
        let matches = self.doc.matches(query, match_case);
        self.status = if query.is_empty() {
            String::new()
        } else {
            format!("{} matches", matches.len())
        };
        self.session = Some(FindSession {
            query: query.to_string(),
            match_case,
            index: if matches.is_empty() { -1 } else { 0 },
            matches: matches.clone(),
        });
        matches
    }

    pub fn search_next(&mut self, query: &str, delta: isize) -> Option<Match> {
        let needs_scan = match &self.session {
            Some(session) => {
                session.matches.is_empty()
                    || session.query != query
                    || (delta > 0 && session.index == -1)
            }
            None => true,
        };
        if needs_scan {
            let match_case = self.session.as_ref().map(|item| item.match_case).unwrap_or(false);
            self.refresh_session(query, match_case);
        }
        let session = self.session.as_mut()?;
        if session.matches.is_empty() {
            self.status = "No matches".to_string();
            return None;
        }
        let len = session.matches.len() as isize;
        if session.index < 0 {
            session.index = if delta < 0 { len - 1 } else { 0 };
        } else {
            session.index = (session.index + delta + len) % len;
        }
        let current = session.current();
        let position = session.index + 1;
        if current.is_some() {
            self.status = format!("{} of {}", position, len);
        }
        current
    }

    pub fn current_match(&self) -> Option<Match> {
        self.session.as_ref().and_then(FindSession::current)
    }

    pub fn cancel_search(&mut self) {
        self.session = None;
        self.status.clear();
    }

    pub fn replace_current(&mut self, query: &str, replacement: &str) -> usize {
        if self.read_only {
            self.status = READ_ONLY_STATUS.to_string();
            return 0;
        }
        if query.is_empty() {
            self.status = "Enter text to find".to_string();
            return 0;
        }
        let match_case = self.session.as_ref().map(|item| item.match_case).unwrap_or(false);
        let matches = self.doc.matches(query, match_case);
        if matches.is_empty() {
            self.status = "No matches".to_string();
            self.session = None;
            return 0;
        }
        let requested = self.current_match();
        let target = requested
            .and_then(|wanted| {
                matches
                    .iter()
                    .find(|candidate| {
                        candidate.block == wanted.block
                            && candidate.start == wanted.start
                            && candidate.end == wanted.end
                    })
                    .cloned()
            })
            .unwrap_or_else(|| matches[0].clone());
        let before_doc = self.doc.clone();
        let before_html = self.html();
        self.doc.replace_at(&target, replacement);
        if self.html() == before_html {
            self.status = "No changes to apply".to_string();
            return 0;
        }
        self.undo.push(before_doc);
        self.save_current();
        self.status = "Replaced 1 occurrences".to_string();
        let previous_index = self.session.as_ref().map(|item| item.index).unwrap_or(0);
        let remaining = self.doc.matches(query, match_case);
        let next_index = if remaining.is_empty() {
            -1
        } else {
            previous_index.min(remaining.len() as isize - 1)
        };
        self.session = Some(FindSession {
            query: query.to_string(),
            match_case,
            matches: remaining,
            index: next_index,
        });
        1
    }

    pub fn replace_all(&mut self, query: &str, replacement: &str) -> usize {
        if self.read_only {
            self.status = READ_ONLY_STATUS.to_string();
            return 0;
        }
        if query.is_empty() {
            self.status = "Enter text to find".to_string();
            return 0;
        }
        let match_case = self.session.as_ref().map(|item| item.match_case).unwrap_or(false);
        let before_doc = self.doc.clone();
        let before_html = self.html();
        let count = self.doc.replace_all_matches(query, replacement, match_case);
        if count == 0 {
            self.status = "No matches".to_string();
            return 0;
        }
        if self.html() == before_html {
            self.status = "No changes to apply".to_string();
            return 0;
        }
        self.undo.push(before_doc);
        self.save_current();
        self.status = format!("Replaced {count} occurrences");
        let remaining = self.doc.matches(query, match_case);
        self.session = Some(FindSession {
            query: query.to_string(),
            match_case,
            matches: remaining.clone(),
            index: if remaining.is_empty() { -1 } else { 0 },
        });
        count
    }

    pub fn undo_replace(&mut self) -> bool {
        if self.read_only {
            self.status = READ_ONLY_STATUS.to_string();
            return false;
        }
        let Some(previous) = self.undo.pop() else {
            self.status = "Nothing to undo".to_string();
            return false;
        };
        self.doc = previous;
        self.save_current();
        self.status = "Replacement undone".to_string();
        true
    }

    pub fn open_find_dialog(&mut self) {
        self.modal_open = true;
        self.modal_html = "<div class=\"gb-fr-dialog\" role=\"dialog\" aria-modal=\"true\"></div>".to_string();
    }

    pub fn press_escape_dialog(&mut self) -> bool {
        assert!(self.modal_open, "no Find dialog is open");
        self.modal_open = false;
        self.modal_html.clear();
        self.cancel_search();
        true
    }

    pub fn render_viewer(&mut self, count: usize) {
        let status = format!(
            "<div class=\"gb-docs-find-status\" role=\"status\" aria-live=\"polite\">{count} matches</div>"
        );
        if count == 0 {
            self.output = status;
            return;
        }
        if self.read_only {
            self.output = format!(
                "{status}<div class=\"gb-docs-find-status gb-docs-find-readonly\" role=\"status\" aria-live=\"polite\">{READ_ONLY_STATUS}</div>"
            );
            return;
        }
        self.output = format!(
            "{status}<div class=\"gb-docs-find-actions\"><button type=\"button\" class=\"gb-fr-btn\" onclick=\"return GBDocsReplaceCurrent(event)\">Replace</button><button type=\"button\" class=\"gb-fr-btn\" onclick=\"return GBDocsReplaceAll(event)\">Replace all</button></div>"
        );
    }

    pub fn viewer_find(&mut self, query: &str) -> Vec<Match> {
        let matches = self.search(query);
        self.render_viewer(matches.len());
        matches
    }

    pub fn viewer_submit(&mut self, query: &str, _replacement: &str) -> Vec<Match> {
        self.viewer_find(query)
    }

    pub fn viewer_notice_readonly(&mut self) {
        self.output = format!(
            "<div class=\"gb-docs-find-status\" role=\"status\" aria-live=\"polite\">{READ_ONLY_STATUS}</div>"
        );
    }

    pub fn viewer_replace_current(
        &mut self,
        query: &str,
        replacement: &str,
        confirm_answer: Option<bool>,
        asked: &mut usize,
    ) -> bool {
        if self.read_only {
            self.viewer_notice_readonly();
            return false;
        }
        if replacement.is_empty() {
            *asked += 1;
            if confirm_answer != Some(true) {
                return false;
            }
        }
        let changed = self.replace_current(query, replacement) > 0;
        self.viewer_find(query);
        changed
    }

    pub fn viewer_replace_all(
        &mut self,
        query: &str,
        replacement: &str,
        confirm_answer: Option<bool>,
        asked: &mut usize,
    ) -> bool {
        if self.read_only {
            self.viewer_notice_readonly();
            return false;
        }
        if replacement.is_empty() {
            *asked += 1;
            if confirm_answer != Some(true) {
                return false;
            }
        }
        let changed = self.replace_all(query, replacement) > 0;
        self.viewer_find(query);
        changed
    }

    pub fn viewer_find_cancel_escape(&mut self) -> (bool, bool) {
        self.output.clear();
        self.cancel_search();
        self.modal_html.clear();
        (false, true)
    }
}
