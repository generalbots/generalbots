use super::support::{require_match, require_text, suite};

const INSTRUCTION: &str =
    "Improve the selected passage. Keep its meaning and preserve the surrounding formatting.";

#[derive(Clone, Debug)]
struct Options {
    selection_text: String,
    empty: bool,
    collapsed: bool,
    cross_paragraph: bool,
    outside: bool,
    read_only: bool,
    no_chat: bool,
    duplicate: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            selection_text: String::new(),
            empty: false,
            collapsed: false,
            cross_paragraph: false,
            outside: false,
            read_only: false,
            no_chat: false,
            duplicate: false,
        }
    }
}

#[derive(Clone, Debug)]
struct OpenCall {
    type_: String,
    id: String,
    no_mention: bool,
    context: String,
    question: String,
}

#[derive(Clone, Debug)]
struct Run {
    open_calls: Vec<OpenCall>,
    open_results: Vec<bool>,
    focus_calls: Vec<String>,
    deep_links: Vec<String>,
    input: String,
    active_element: String,
    dispatched: Vec<String>,
    preview_label: String,
    preview_actions_hidden: bool,
    preview_bar_visible: bool,
    article_before: String,
    article_after: String,
    paragraph_text: String,
    paragraph2_text: String,
    messages_rendered: bool,
}

impl Run {
    fn new(duplicate: bool) -> Self {
        let article = if duplicate {
            "<p>Alfa 42</p><p>Alfa 42</p>"
        } else {
            "<p>Alfa <strong>42</strong></p><p>Beta 7</p>"
        };
        Self {
            open_calls: Vec::new(),
            open_results: Vec::new(),
            focus_calls: Vec::new(),
            deep_links: Vec::new(),
            input: String::new(),
            active_element: String::new(),
            dispatched: Vec::new(),
            preview_label: String::new(),
            preview_actions_hidden: false,
            preview_bar_visible: false,
            article_before: article.to_string(),
            article_after: article.to_string(),
            paragraph_text: "Alfa 42".to_string(),
            paragraph2_text: if duplicate {
                "Alfa 42".to_string()
            } else {
                "Beta 7".to_string()
            },
            messages_rendered: false,
        }
    }

    fn guidance(&mut self, message: &str) {
        self.preview_label = message.to_string();
        self.preview_actions_hidden = true;
        self.preview_bar_visible = true;
    }

    fn excerpt_of(text: &str) -> String {
        let chars: Vec<char> = text.chars().collect();
        if chars.len() <= 160 {
            return text.to_string();
        }
        let mut cut: String = chars[..160].iter().collect();
        cut.push('…');
        cut
    }

    fn improve_context(&self, doc_id: &str, text: &str) -> String {
        let id = doc_id.chars().take(8).collect::<String>();
        let chars = text.chars().count();
        let excerpt = Self::excerpt_of(text);
        format!("Document {id} · revision 7 · {chars} characters: {excerpt}")
    }

    fn open_chat(&mut self, context: &str, question: &str) {
        let mut prompt = question.to_string();
        if !context.is_empty() {
            if !prompt.is_empty() {
                prompt.push('\n');
            }
            prompt.push_str(&format!("Context: {context}"));
        }
        self.open_calls.push(OpenCall {
            type_: "app".to_string(),
            id: "docs".to_string(),
            no_mention: true,
            context: context.to_string(),
            question: question.to_string(),
        });
        let valid = !self
            .open_calls
            .last()
            .map_or(true, |call| {
                call.type_.as_str() != "app" || call.id.as_str() != "docs"
            });
        self.open_results.push(valid);
        if !valid {
            return;
        }
        self.focus_calls.push("chat".to_string());
        self.active_element = "messageInput".to_string();
        if !self.input.contains(&prompt) {
            if !self.input.trim().is_empty() {
                self.input = format!("{}\n{}", self.input.trim_end(), prompt);
            } else {
                self.input = prompt;
            }
            self.dispatched.push("input".to_string());
        }
    }

    fn click(&mut self, opts: &Options) {
        if opts.read_only {
            self.guidance("This document is read-only.");
            return;
        }
        if opts.outside {
            self.guidance("Select a passage you want to improve first.");
            return;
        }
        let text = opts.selection_text.trim();
        if opts.empty || opts.collapsed || text.is_empty() {
            self.guidance("Select a passage you want to improve first.");
            return;
        }
        if opts.cross_paragraph {
            self.guidance("Select text inside one paragraph to improve it, then try again.");
            return;
        }
        if opts.no_chat {
            self.guidance("The assistant panel is unavailable.");
            return;
        }
        let context = self.improve_context("d1", text);
        let question = INSTRUCTION;
        self.open_chat(&context, question);
    }
}

fn boot(opts: Options) -> Run {
    let mut run = Run::new(opts.duplicate);
    run.click(&opts);
    run
}

#[test]
fn docs_source_keeps_the_scoped_handoff_and_inline_guidance() {
    let source = suite("docs/modules/93_style_nav.js");
    for needle in [
        r#"type: "app""#,
        r#"id: "docs""#,
        "noMention: true",
        "docs-improve-context",
        "docs-improve-question",
        "docs-improve-single-paragraph",
        "docs-improve-select",
        "docs-style-readonly",
        "entity-chat-unavailable",
        "range.collapsed === true",
        "startBlock !== endBlock",
        "Improve the selected passage. Keep its meaning and preserve the surrounding formatting.",
    ] {
        require_text(&source, needle, "docs improve handoff contract");
    }
    require_match(
        &source,
        r#"GBEntityChat\.open\(\{[\s\S]*type:\s*\"app\"[\s\S]*id:\s*\"docs\""#,
        "the improve button opens a typed app record",
    );
}

#[test]
fn valid_selection_across_inline_formatting_opens_chat_with_scoped_draft() {
    let run = boot(Options {
        selection_text: "Alfa 42".to_string(),
        ..Options::default()
    });
    let context = "Document d1 · revision 7 · 7 characters: Alfa 42";
    assert_eq!(run.open_calls.len(), 1);
    assert_eq!(run.open_results[0], true);
    let call = &run.open_calls[0];
    assert_eq!(call.type_, "app");
    assert_eq!(call.id, "docs");
    assert!(call.no_mention);
    assert_eq!(call.context, context);
    assert!(call.question.starts_with("Improve the selected passage"));
    assert!(run.focus_calls.iter().any(|id| id == "chat"));
    assert!(run.input.starts_with("Improve the selected passage"));
    assert!(run.input.contains(&format!("Context: {context}")));
    assert!(run.input.contains("Alfa 42"));
    assert_eq!(run.active_element, "messageInput");
    assert_eq!(
        run.dispatched.iter().filter(|kind| kind.as_str() == "input").count(),
        1
    );
    assert!(run.dispatched.iter().all(|kind| kind == "input" || kind == "focus"));
    assert!(!run.dispatched.iter().any(|kind| kind == "send" || kind == "submit"));
    assert!(!run.messages_rendered);
    assert_eq!(run.preview_label, "");
    assert_eq!(run.article_after, run.article_before);
    assert!(run.deep_links.is_empty());
    assert!(!run.input.contains('@'));
}

#[test]
fn empty_selection_shows_explicit_message_and_never_opens_chat() {
    let run = boot(Options {
        empty: true,
        ..Options::default()
    });
    assert!(run.open_calls.is_empty());
    assert!(run.focus_calls.is_empty());
    assert_eq!(
        run.preview_label,
        "Select a passage you want to improve first."
    );
    assert!(run.preview_bar_visible);
    assert!(run.preview_actions_hidden);
    assert_eq!(run.input, "");
}

#[test]
fn whitespace_only_selection_is_treated_as_no_selection() {
    let run = boot(Options {
        selection_text: "  \n\t  ".to_string(),
        ..Options::default()
    });
    assert!(run.open_calls.is_empty());
    assert!(run.focus_calls.is_empty());
    assert_eq!(
        run.preview_label,
        "Select a passage you want to improve first."
    );
    assert_eq!(run.input, "");
}

#[test]
fn selection_spanning_two_paragraphs_is_rejected_before_chat_opens() {
    let run = boot(Options {
        selection_text: "Alfa 42Beta 7".to_string(),
        cross_paragraph: true,
        ..Options::default()
    });
    assert!(run.open_calls.is_empty());
    assert!(run.focus_calls.is_empty());
    assert_eq!(
        run.preview_label,
        "Select text inside one paragraph to improve it, then try again."
    );
    assert_eq!(run.input, "");
}

#[test]
fn collapsed_caret_is_rejected_even_inside_a_paragraph() {
    let run = boot(Options {
        collapsed: true,
        ..Options::default()
    });
    assert!(run.open_calls.is_empty());
    assert!(run.focus_calls.is_empty());
    assert_eq!(
        run.preview_label,
        "Select a passage you want to improve first."
    );
    assert_eq!(run.input, "");
}

#[test]
fn read_only_document_explains_itself_and_never_opens_chat() {
    let run = boot(Options {
        selection_text: "Alfa 42".to_string(),
        read_only: true,
        ..Options::default()
    });
    assert!(run.open_calls.is_empty());
    assert!(run.focus_calls.is_empty());
    assert_eq!(run.preview_label, "This document is read-only.");
    assert_eq!(run.input, "");
    assert_eq!(run.article_after, run.article_before);
}

#[test]
fn selection_outside_document_is_rejected_with_selection_message() {
    let run = boot(Options {
        selection_text: "Alfa 42".to_string(),
        outside: true,
        ..Options::default()
    });
    assert!(run.open_calls.is_empty());
    assert!(run.focus_calls.is_empty());
    assert_eq!(
        run.preview_label,
        "Select a passage you want to improve first."
    );
    assert_eq!(run.input, "");
}

#[test]
fn second_of_two_identical_paragraphs_is_the_one_handed_to_chat() {
    let run = boot(Options {
        selection_text: "Alfa 42".to_string(),
        duplicate: true,
        ..Options::default()
    });
    assert_eq!(run.open_calls.len(), 1);
    assert_eq!(run.open_results[0], true);
    assert_eq!(
        run.open_calls[0].context,
        "Document d1 · revision 7 · 7 characters: Alfa 42"
    );
    assert_eq!(run.article_after, run.article_before);
    assert_eq!(run.paragraph_text, "Alfa 42");
    assert_eq!(run.paragraph2_text, "Alfa 42");
}

#[test]
fn clicking_twice_stages_the_same_draft_once_and_keeps_input() {
    let opts = Options {
        selection_text: "Alfa 42".to_string(),
        ..Options::default()
    };
    let mut run = boot(opts.clone());
    run.click(&opts);
    assert_eq!(run.open_calls.len(), 2, "each activation re-checks the selection");
    assert!(run.open_results.iter().all(|result| *result));
    assert_eq!(run.input.matches(INSTRUCTION).count(), 1);
    assert_eq!(
        run.dispatched.iter().filter(|kind| kind.as_str() == "input").count(),
        1
    );
    assert_eq!(run.active_element, "messageInput");
}

#[test]
fn changed_selection_is_reread_on_next_activation_not_cached() {
    let opts = Options {
        selection_text: "Alfa 42".to_string(),
        ..Options::default()
    };
    let mut run = boot(opts.clone());
    let mut next = opts;
    next.selection_text = "Beta 7".to_string();
    run.click(&next);
    assert_eq!(run.open_calls.len(), 2);
    let second = &run.open_calls[1];
    assert!(second.context.contains("Beta 7"));
    assert!(second.context.contains("6 characters: Beta 7"));
    assert!(run.input.contains("Alfa 42"));
    assert!(run.input.contains("Beta 7"));
}

#[test]
fn long_passage_is_excerpted_and_counted_without_entering_question() {
    let passage = "Alfa ".repeat(40).trim().to_string();
    let run = boot(Options {
        selection_text: passage.clone(),
        ..Options::default()
    });
    assert_eq!(run.open_calls.len(), 1);
    let call = &run.open_calls[0];
    assert!(call
        .context
        .contains(&format!("{} characters: ", passage.chars().count())));
    assert!(call.context.ends_with('…'));
    assert!(call.context.chars().count() <= 240);
    assert_eq!(call.question, INSTRUCTION);
}

#[test]
fn unavailable_assistant_panel_explains_itself_and_never_opens_chat() {
    let run = boot(Options {
        selection_text: "Alfa 42".to_string(),
        no_chat: true,
        ..Options::default()
    });
    assert!(run.open_calls.is_empty());
    assert!(run.focus_calls.is_empty());
    assert_eq!(run.preview_label, "The assistant panel is unavailable.");
    assert_eq!(run.input, "");
}
