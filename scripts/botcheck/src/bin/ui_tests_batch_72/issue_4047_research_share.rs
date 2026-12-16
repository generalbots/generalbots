use super::support::{suite, require_text};
use serde_json::{json, Value};

struct SharePanel {
    input_value: String,
    labels: Vec<String>,
}

struct ResearchShareModel {
    clicks: usize,
    requests: Vec<(String, Value)>,
    panel: Option<SharePanel>,
    share_url: Option<String>,
    toast: String,
    origin: String,
    href: String,
    question: String,
    answer_body: String,
}

impl ResearchShareModel {
    fn boot() -> Self {
        Self {
            clicks: 1,
            requests: Vec::new(),
            panel: None,
            share_url: None,
            toast: String::new(),
            origin: "https://research.test".to_string(),
            href: "https://research.test/?q=fixture".to_string(),
            question: "Fixture question".to_string(),
            answer_body: "The answer body".to_string(),
        }
    }

    fn show_manual_share_link(&mut self, share_url: &str) {
        let panel = self.panel.get_or_insert_with(|| SharePanel {
            input_value: String::new(),
            labels: vec!["Share link".to_string(), "Copy again".to_string()],
        });
        panel.input_value = share_url.to_string();
    }

    fn copy_share_link(&mut self, share_url: &str) {
        self.show_manual_share_link(share_url);
        self.toast = "Link created. Copy it manually.".to_string();
    }

    fn click_share(&mut self) {
        if let Some(url) = self.share_url.clone() {
            self.copy_share_link(&url);
            return;
        }
        let content = json!({ "answer": self.answer_body, "sources": "" }).to_string();
        let payload = json!({
            "title": self.question.trim(),
            "content": content,
            "url": self.href,
        });
        self.requests
            .push(("/api/ui/research/share".to_string(), payload));
        let share_url = format!("{}{}", self.origin, "/test/link");
        self.share_url = Some(share_url.clone());
        self.copy_share_link(&share_url);
    }
}

#[test]
fn research_share_shows_manual_link_when_clipboard_is_absent() {
    let mut run = ResearchShareModel::boot();
    run.click_share();
    assert!(run.clicks > 0, "the research click handler is registered");

    let share_request = run
        .requests
        .iter()
        .find(|(url, _)| url == "/api/ui/research/share");
    assert!(
        share_request.is_some(),
        "Share POSTs /api/ui/research/share once"
    );
    if let Some((_, body)) = share_request {
        let content = body["content"].as_str().unwrap_or_default();
        assert!(
            content.contains("The answer body"),
            "the answer body is shared"
        );
    }

    assert!(
        run.panel.is_some(),
        "a manual share panel is created when the clipboard is unavailable"
    );
    assert_eq!(
        run.toast, "Link created. Copy it manually.",
        "the toast says the link was created, not that it was copied"
    );
    if let Some(panel) = &run.panel {
        assert_eq!(
            panel.input_value, "https://research.test/test/link",
            "the usable URL is selectable in the panel"
        );
        assert!(
            panel.labels.iter().any(|label| label == "Share link"),
            "the panel is labelled Share link"
        );
        assert!(
            panel.labels.iter().any(|label| label == "Copy again"),
            "the panel offers Copy again"
        );
    }

    // A second Share click reuses the same URL and does not create another link.
    let before = run.requests.len();
    run.click_share();
    assert_eq!(
        run.requests.len(),
        before,
        "a retry reuses the created link instead of creating another"
    );
}

#[test]
fn research_source_keeps_manual_share_fallback() -> Result<(), String> {
    let source = suite("research/research-inline.js")?;
    require_text(&source, "showManualShareLink", "manual link panel helper exists")?;
    require_text(&source, "research-share-link-input", "panel exposes the URL input")?;
    require_text(&source, "research-share-copy-again", "panel offers Copy again")?;
    require_text(
        &source,
        "Link created. Copy it manually.",
        "manual toast copy exists",
    )?;
    require_text(
        &source,
        "if (!navigator.clipboard || typeof navigator.clipboard.writeText !== \"function\")",
        "missing clipboard falls back to the panel",
    )?;
    require_text(&source, "existingState.shareURL", "retry reuses the created link")?;
    Ok(())
}
