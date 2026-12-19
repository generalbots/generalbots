use super::improve_article::{block_index_for, operation_for, Anchor, Article, Panel, SaveCall, UndoCall};
use std::collections::BTreeSet;

const INITIAL_PARAGRAPHS: [&str; 2] = ["Receita de batatas.", "Colha batatas maduras."];

pub struct ImproveModel {
    pub(crate) article: Option<Article>,
    pub(crate) removed_text: Option<String>,
    pub(crate) anchor: Option<Anchor>,
    pub(crate) proposal: String,
    pub(crate) awaiting: bool,
    pub(crate) hint: Option<String>,
    pub(crate) panel: Option<Panel>,
    pub(crate) used: BTreeSet<String>,
    pub(crate) sequence: usize,
    pub(crate) highlight: Option<usize>,
    pub save_calls: Vec<SaveCall>,
    pub copies: Vec<String>,
    pub undoCalls: Vec<UndoCall>,
    pub(crate) undo_native: bool,
    pub(crate) selected: Option<(usize, usize)>,
    pub suggestions: Vec<String>,
    pub question_value: String,
    pub question_anchor: String,
    pub input_anchor: String,
    pub input_value: String,
    pub(crate) last_original_text: String,
}

impl ImproveModel {
    pub fn scenario(undo_native: bool) -> Self {
        let paragraphs = INITIAL_PARAGRAPHS
            .iter()
            .map(|part| (*part).to_string())
            .collect();
        Self {
            article: Some(Article::new("d1", "7", paragraphs)),
            removed_text: None,
            anchor: None,
            proposal: String::new(),
            awaiting: false,
            hint: None,
            panel: None,
            used: BTreeSet::new(),
            sequence: 0,
            highlight: None,
            save_calls: Vec::new(),
            copies: Vec::new(),
            undoCalls: Vec::new(),
            undo_native,
            selected: None,
            suggestions: vec![
                "Expand this selected passage".to_string(),
                "Explain this concept in simpler words".to_string(),
                "Compare this passage with its surrounding section".to_string(),
                "Give one practical example".to_string(),
                "Summarize this in one sentence".to_string(),
                "Adapt this for a beginner reader".to_string(),
            ],
            question_value: String::new(),
            question_anchor: String::new(),
            input_anchor: String::new(),
            input_value: String::new(),
            last_original_text: String::new(),
        }
    }

    pub(crate) fn text(&self) -> String {
        match &self.article {
            Some(article) => article.text(),
            None => match &self.removed_text {
                Some(value) => value.clone(),
                None => String::new(),
            },
        }
    }

    pub fn article_text(&self) -> String {
        self.text()
    }

    pub fn original_contains_batatas(&self) -> bool {
        self.last_original_text.contains("batatas") || self.text().contains("batatas")
    }

    pub fn paragraph_count(&self) -> usize {
        match &self.article {
            Some(article) => article.paragraphs.len(),
            None => 0,
        }
    }

    pub fn paragraph_text(&self, index: usize) -> String {
        match &self.article {
            Some(article) => match article.paragraphs.get(index) {
                Some(value) => value.clone(),
                None => String::new(),
            },
            None => String::new(),
        }
    }

    pub fn pane(&self) -> Option<&Panel> {
        self.panel.as_ref()
    }

    pub fn hint_text(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    pub fn anchor(&self) -> Option<&Anchor> {
        self.anchor.as_ref()
    }

    pub fn awaiting(&self) -> bool {
        self.awaiting
    }

    pub fn highlight(&self) -> Option<usize> {
        self.highlight
    }

    pub fn select_second(&mut self) {
        let text = self.text();
        let start = match text.rfind("batatas") {
            Some(value) => value,
            None => 0,
        };
        self.selected = Some((start, start + "batatas".len()));
        self.last_original_text = text;
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
    }

    pub fn activate_docs(&mut self) -> usize {
        self.suggestions.len()
    }

    pub fn capture(&mut self, question: &str, operation: Option<&str>) -> Option<String> {
        let article = self.article.as_ref()?;
        if article.read_only {
            return None;
        }
        let (start, end) = self.selected?;
        let text = article.text();
        let selected = text.get(start..end)?;
        if selected.trim().is_empty() {
            return None;
        }
        self.sequence += 1;
        let id = format!("docs-improve-{}", self.sequence);
        let operation = match operation {
            Some(value) => value.to_string(),
            None => operation_for(question),
        };
        self.anchor = Some(Anchor {
            id: id.clone(),
            doc_id: article.doc_id.clone(),
            revision: article.revision.clone(),
            start,
            end,
            text: selected.to_string(),
            operation,
        });
        self.proposal.clear();
        self.awaiting = false;
        self.hint = None;
        self.panel = None;
        self.highlight = block_index_for(&article.paragraphs, start);
        Some(id)
    }

    pub fn choose_suggestion(&mut self, value: &str) -> String {
        let operation = operation_for(value);
        if self.anchor.is_none() {
            self.capture(value, Some(&operation));
        } else if let Some(anchor) = self.anchor.as_mut() {
            anchor.operation = operation.clone();
        }
        self.awaiting = operation != "discuss";
        match &self.anchor {
            Some(anchor) => anchor.id.clone(),
            None => String::new(),
        }
    }

    pub fn click_suggestion(&mut self, value: &str) {
        self.question_value = value.to_string();
        let anchor_id = self.choose_suggestion(value);
        if !anchor_id.is_empty() {
            self.question_anchor = anchor_id;
        }
    }

    pub fn click_ask(&mut self) {
        if self.question_value.trim().is_empty() {
            return;
        }
        self.input_anchor = self.question_anchor.clone();
        self.input_value = format!(
            "{}\nContext: Visible context from docs.",
            self.question_value
        );
    }

    pub fn offer(&mut self, text: &str, complete: bool, anchor_id: Option<&str>) -> bool {
        let trimmed = text.trim();
        if !complete || trimmed.is_empty() || self.anchor.is_none() {
            return false;
        }
        if let Some(expected) = anchor_id {
            match &self.anchor {
                Some(anchor) if anchor.id == expected => {}
                _ => return false,
            }
        }
        self.proposal = trimmed.to_string();
        self.awaiting = false;
        if self.panel.is_some() {
            self.render_panel();
        } else {
            self.hint = Some("Review change".to_string());
        }
        self.hint.is_some() || self.panel.is_some()
    }

    fn complete_proposal(value: &str) -> bool {
        let trimmed = value.trim();
        if trimmed.is_empty() || trimmed.len() > 8000 {
            return false;
        }
        let lower = trimmed.to_lowercase();
        let fence = match super::support::regex(r"```") {
            Ok(re) => re.is_match(trimmed),
            Err(_) => false,
        };
        !fence && !lower.starts_with("error") && !lower.starts_with("failed")
    }

    pub fn propose(&mut self, text: &str) {
        if !self.awaiting {
            return;
        }
        let anchor_id = match &self.anchor {
            Some(anchor) => anchor.id.clone(),
            None => return,
        };
        if self.input_anchor != anchor_id {
            return;
        }
        if !Self::complete_proposal(text) {
            return;
        }
        self.offer(text, true, Some(&anchor_id));
    }

    pub fn click_hint(&mut self) {
        if self.anchor.is_none() || self.proposal.trim().is_empty() {
            return;
        }
        self.render_panel();
        self.hint = None;
    }
}
