use std::cell::RefCell;
use std::rc::Rc;

use super::mini_dom::{create_document, Document, NodeExt, NodeRef};

pub struct Deferred<T> {
    outcome: Rc<RefCell<Option<Result<T, String>>>>,
}

impl<T> Deferred<T> {
    pub fn new() -> Self {
        Self {
            outcome: Rc::new(RefCell::new(None)),
        }
    }
    pub fn resolve(&self, value: T) {
        let mut slot = self.outcome.borrow_mut();
        if slot.is_none() {
            *slot = Some(Ok(value));
        }
    }
    pub fn reject(&self, error: &str) {
        let mut slot = self.outcome.borrow_mut();
        if slot.is_none() {
            *slot = Some(Err(error.to_string()));
        }
    }
    pub fn is_resolved(&self) -> bool {
        self.outcome.borrow().is_some()
    }
    pub fn take(&self) -> Option<Result<T, String>> {
        self.outcome.borrow_mut().take()
    }
}

impl<T> Default for Deferred<T> {
    fn default() -> Self {
        Self::new()
    }
}

pub fn flush<F: FnMut()>(rounds: Option<u32>, mut step: F) -> u32 {
    let count = rounds.unwrap_or(20);
    for _ in 0..count {
        step();
    }
    count
}

pub fn t(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut text = match fallback {
        Some(value) => value.to_string(),
        None => key.to_string(),
    };
    for (name, value) in params {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

pub fn escape_html(value: Option<&str>) -> String {
    match value {
        None => String::new(),
        Some(raw) => raw
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;"),
    }
}

pub fn element(doc: &Document, tag: Option<&str>, id: Option<&str>) -> NodeRef {
    let node = doc.create_element(tag.unwrap_or("div"));
    if let Some(id) = id {
        if !id.is_empty() {
            node.set_attribute("id", id);
        }
    }
    doc.body().append_child(&node);
    node
}

pub fn app_root(doc: &Document, app: &str) -> NodeRef {
    let node = doc.create_element("div");
    node.set_attribute("data-gb-app", app);
    doc.body().append_child(&node);
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_utils_translation_and_escaping() {
        assert_eq!(t("key.only", None, &[]), "key.only");
        assert_eq!(
            t("key", Some("Hello {name} / {name}"), &[("name", "Ana")]),
            "Hello Ana / Ana"
        );
        assert_eq!(t("key", Some("{count} notes"), &[]), "{count} notes");
        assert_eq!(escape_html(None), "");
        assert_eq!(
            escape_html(Some("<a href=\"x\">&'</a>")),
            "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;"
        );
    }

    #[test]
    fn offline_utils_deferred_and_flush() {
        let gate: Deferred<String> = Deferred::new();
        assert!(!gate.is_resolved());
        gate.resolve("ok".into());
        gate.resolve("later".into());
        assert!(gate.is_resolved());
        assert_eq!(gate.take(), Some(Ok("ok".to_string())));
        assert_eq!(gate.take(), None);
        let failed: Deferred<u32> = Deferred::new();
        failed.reject("offline test");
        assert_eq!(failed.take(), Some(Err("offline test".to_string())));
        let mut ticks = 0;
        assert_eq!(flush(None, || ticks += 1), 20);
        assert_eq!(ticks, 20);
        let mut explicit = 0;
        assert_eq!(flush(Some(3), || explicit += 1), 3);
        assert_eq!(explicit, 3);
    }

    #[test]
    fn offline_utils_dom_helpers_append_to_body() {
        let doc = create_document();
        let custom = element(&doc, Some("section"), Some("panel"));
        assert_eq!(custom.tag_name(), "SECTION");
        assert_eq!(custom.id(), "panel");
        let default = element(&doc, None, None);
        assert_eq!(default.tag_name(), "DIV");
        assert!(default.has_attribute("id") == false);
        let root = app_root(&doc, "notes");
        assert_eq!(root.get_attribute("data-gb-app").as_deref(), Some("notes"));
        let body = doc.body();
        assert_eq!(body.children().len(), 3);
        assert!(body.children()[2].get_attribute("data-gb-app").as_deref() == Some("notes"));
    }
}
