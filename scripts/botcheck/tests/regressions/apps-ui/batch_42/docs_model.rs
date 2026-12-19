use super::docs_dom::Dom;
use super::docs_match::{build_regex, DocMatch, Options};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Dialog {
    pub find: String,
    pub replace: String,
    pub options: Options,
    pub result_html: String,
    pub preview: Vec<PreviewRow>,
}

impl Dialog {
    pub fn new(find: &str, replace: &str, options: Options) -> Self {
        Self {
            find: find.to_string(),
            replace: replace.to_string(),
            options,
            result_html: String::new(),
            preview: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PreviewRow {
    pub location: String,
    pub snippet: String,
    pub change: String,
}

#[derive(Clone, Debug)]
pub struct Save {
    pub doc_id: String,
    pub html: String,
}

#[derive(Clone, Debug)]
pub struct Identity {
    pub article: usize,
    pub instance: u64,
    pub doc_id: String,
    pub revision: u64,
}

#[derive(Clone, Debug)]
struct Transaction {
    article: usize,
    instance: u64,
    doc_id: String,
    revision: u64,
    html: String,
    applied_html: String,
}

#[derive(Default)]
pub struct DocsWorld {
    pub dom: Dom,
    pub active: Option<usize>,
    pub saves: Vec<Save>,
    pub status: String,
    undo_stack: Vec<Transaction>,
    stale_reason: String,
    active_editor: Option<Identity>,
    instances: HashMap<usize, u64>,
    revisions: HashMap<usize, u64>,
    next_instance: u64,
}

impl DocsWorld {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_article(&mut self, doc_id: &str, html: &str) -> usize {
        let id = self.dom.new_article(doc_id, html);
        if self.active.is_none() {
            self.active = Some(id);
        }
        id
    }

    pub fn set_active(&mut self, article: Option<usize>) {
        self.active = article;
    }

    fn ensure_instance(&mut self, article: usize) -> u64 {
        if let Some(value) = self.instances.get(&article) {
            return *value;
        }
        self.next_instance += 1;
        let value = self.next_instance;
        self.instances.insert(article, value);
        value
    }

    fn revision_of(&mut self, article: usize) -> u64 {
        *self.revisions.entry(article).or_insert(0)
    }

    fn invalidate_history(&mut self, reason: &str) {
        self.undo_stack.clear();
        self.stale_reason = reason.to_string();
    }

    pub fn editor_identity(&mut self) -> Option<Identity> {
        let article = self.active?;
        let instance = self.ensure_instance(article);
        let revision = self.revision_of(article);
        let doc_id = self.dom.doc_id(article);
        let same = self.active_editor.as_ref().is_some_and(|active| {
            active.article == article
                && active.instance == instance
                && active.doc_id == doc_id
        });
        if same {
            return Some(Identity {
                article,
                instance,
                doc_id,
                revision,
            });
        }
        let next_revision = revision + 1;
        self.revisions.insert(article, next_revision);
        let state = Identity {
            article,
            instance,
            doc_id,
            revision: next_revision,
        };
        self.active_editor = Some(state.clone());
        self.invalidate_history("document-change");
        Some(state)
    }

    // The shipped module asks the global active editor for identity even when
    // replaceAll receives an explicit second-window article.
    fn identity_for(&mut self, _article: usize) -> Option<Identity> {
        self.editor_identity()
    }

    pub fn mark_editor_stale(&mut self, reason: &str) -> bool {
        let Some(article) = self.active else {
            self.invalidate_history(reason);
            return false;
        };
        let instance = self.ensure_instance(article);
        let next_revision = self.revision_of(article) + 1;
        self.revisions.insert(article, next_revision);
        let state = Identity {
            article,
            instance,
            doc_id: self.dom.doc_id(article),
            revision: next_revision,
        };
        self.active_editor = Some(state);
        self.invalidate_history(reason);
        true
    }

    fn same_transaction(&self, transaction: &Transaction, identity: &Identity) -> bool {
        if transaction.article != identity.article
            || transaction.instance != identity.instance
            || transaction.doc_id != identity.doc_id
            || transaction.revision != identity.revision
        {
            return false;
        }
        self.dom.inner_html(identity.article) == transaction.applied_html
    }

    fn save(&mut self, article: usize) {
        self.saves.push(Save {
            doc_id: self.dom.doc_id(article),
            html: self.dom.inner_html(article),
        });
    }

    fn undo_unavailable(&mut self) -> bool {
        self.status =
            "Undo unavailable: the document changed since the replacement".to_string();
        false
    }

    pub fn replace_all(&mut self, dialog: &Dialog, target: Option<usize>) -> usize {
        let Some(article) = target.or(self.active) else {
            return 0;
        };
        if dialog.find.is_empty() {
            self.status = "Enter text to find".to_string();
            return 0;
        }
        if dialog.options.regex && build_regex(&dialog.find, &dialog.options).is_none() {
            self.status = "Invalid regular expression".to_string();
            return 0;
        }
        let options = dialog.options.clone();
        let matches = self.dom.find_matches(article, &dialog.find, &options);
        let before = self.dom.inner_html(article);
        let mut map = HashMap::new();
        let clone = self.dom.clone_subtree(article, &mut map);
        let count = self
            .dom
            .apply_to_clone(clone, &map, &matches, &dialog.replace);
        if count == 0 {
            self.status = "No matches".to_string();
            return 0;
        }
        let after = self.dom.inner_html(clone);
        if after == before {
            self.status = "No changes to apply".to_string();
            return 0;
        }
        let identity = self.identity_for(article);
        let transaction = Transaction {
            article,
            instance: identity.as_ref().map_or(0, |i| i.instance),
            doc_id: identity
                .as_ref()
                .map_or_else(|| self.dom.doc_id(article), |i| i.doc_id.clone()),
            revision: identity.as_ref().map_or(0, |i| i.revision),
            html: before,
            applied_html: after.clone(),
        };
        self.undo_stack.push(transaction);
        self.stale_reason.clear();
        self.dom.set_inner_html(article, &after);
        self.save(article);
        self.status = format!("Replaced {count} occurrences");
        count
    }

    pub fn undo_replace(&mut self) -> bool {
        let pending = self.undo_stack.last().cloned();
        let article = self.active;
        let identity = self.editor_identity();
        let Some(pending) = pending else {
            if !self.stale_reason.is_empty() {
                self.stale_reason.clear();
                return self.undo_unavailable();
            }
            self.status = "Nothing to undo".to_string();
            return false;
        };
        let valid = match (article, identity.as_ref()) {
            (Some(_), Some(identity)) => self.same_transaction(&pending, identity),
            _ => false,
        };
        if !valid {
            self.invalidate_history("stale");
            self.stale_reason.clear();
            return self.undo_unavailable();
        }
        self.undo_stack.pop();
        self.stale_reason.clear();
        if let Some(article) = article {
            self.dom.set_inner_html(article, &pending.html);
            self.save(article);
        }
        self.status = "Replacement undone".to_string();
        true
    }

    pub fn search(&mut self, dialog: &mut Dialog, target: Option<usize>) -> Vec<DocMatch> {
        let Some(article) = target.or(self.active) else {
            return Vec::new();
        };
        let options = dialog.options.clone();
        let matches = if dialog.find.is_empty()
            || (options.regex && build_regex(&dialog.find, &options).is_none())
        {
            Vec::new()
        } else {
            self.dom.find_matches(article, &dialog.find, &options)
        };
        self.refresh_preview(dialog, &matches);
        matches
    }
}
