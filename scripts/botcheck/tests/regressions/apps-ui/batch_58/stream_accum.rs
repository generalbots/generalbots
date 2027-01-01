use super::support::{require_text, suite};
use regex::Regex;

#[derive(Clone, Debug)]
struct Persisted {
    role: String,
    content: String,
    id: Option<String>,
    reasoning: String,
}

#[derive(Clone, Debug)]
struct UiMessage {
    id: Option<String>,
    paragraphs: Vec<String>,
    thinking: bool,
}

#[derive(Clone, Debug)]
struct ChatEnv {
    is_streaming: bool,
    streaming_message_id: Option<String>,
    current_streaming_content: String,
    current_reasoning: String,
    streaming_buffer: String,
    gb_stream_pending: bool,
    persisted: Vec<Persisted>,
    messages: Vec<UiMessage>,
}

fn paragraphs(text: &str) -> Vec<String> {
    let re = Regex::new(r"\n{2,}").unwrap_or_else(|error| { assert!(false, "paragraph split regex: {error:?}"); unreachable!() });
    re.split(text)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect()
}

impl ChatEnv {
    fn new() -> Self {
        Self {
            is_streaming: false,
            streaming_message_id: None,
            current_streaming_content: String::new(),
            current_reasoning: String::new(),
            streaming_buffer: String::new(),
            gb_stream_pending: false,
            persisted: Vec::new(),
            messages: Vec::new(),
        }
    }

    fn add_message(&mut self, role: &str, content: &str, id: Option<String>, reasoning: &str) {
        self.persisted.push(Persisted {
            role: role.to_string(),
            content: content.to_string(),
            id: id.clone(),
            reasoning: reasoning.to_string(),
        });
        self.messages.push(UiMessage {
            id,
            paragraphs: paragraphs(content),
            thinking: !reasoning.trim().is_empty(),
        });
    }

    fn chunk(&mut self, content: &str, reasoning: &str) {
        if content.is_empty() && reasoning.is_empty() {
            return;
        }
        if !self.is_streaming && !self.gb_stream_pending {
            self.gb_stream_pending = true;
            self.current_streaming_content.clear();
            self.current_reasoning.clear();
            self.streaming_buffer.clear();
        }
        self.current_streaming_content.push_str(content);
        self.current_reasoning.push_str(reasoning);
        self.streaming_buffer = self.current_streaming_content.clone();

        let visible_content = !self.current_streaming_content.trim().is_empty();
        let visible_reasoning = !self.current_reasoning.trim().is_empty();
        if !visible_content && !visible_reasoning {
            return;
        }
        if !self.is_streaming {
            self.gb_stream_pending = false;
            self.is_streaming = true;
            self.streaming_message_id = Some("streaming-1".to_string());
            let id = self.streaming_message_id.clone();
            let content = self.current_streaming_content.clone();
            let reasoning = self.current_reasoning.clone();
            self.add_message("bot", &content, id, &reasoning);
            let rendered = paragraphs(&self.current_streaming_content);
            let thinking = !self.current_reasoning.trim().is_empty();
            if let Some(message) = self.messages.last_mut() {
                message.paragraphs = rendered;
                message.thinking = thinking;
            }
        } else {
            let id = self.streaming_message_id.clone();
            let rendered = paragraphs(&self.current_streaming_content);
            let thinking = !self.current_reasoning.trim().is_empty();
            if let Some(id) = id {
                if let Some(message) = self.messages.iter_mut().find(|item| item.id == Some(id.clone())) {
                    message.paragraphs = rendered;
                    message.thinking = thinking;
                }
            }
        }
    }

    fn complete(&mut self, content: &str) {
        let accumulated = if self.is_streaming || self.gb_stream_pending {
            self.current_streaming_content.clone()
        } else {
            String::new()
        };
        let final_content = if !accumulated.trim().is_empty() {
            accumulated
        } else {
            content.to_string()
        };
        let final_reasoning = self.current_reasoning.clone();
        let has_answer = !final_content.trim().is_empty() || !final_reasoning.trim().is_empty();
        if !has_answer && !self.is_streaming {
            return;
        }
        if self.is_streaming {
            if let Some(id) = self.streaming_message_id.take() {
                self.messages.retain(|item| item.id.as_deref() != Some(id.as_str()));
            }
        }
        if !final_content.is_empty() {
            self.add_message("bot", &final_content, None, &final_reasoning);
        } else if !final_reasoning.trim().is_empty() {
            self.add_message("bot", "", None, &final_reasoning);
        }
        self.is_streaming = false;
        self.current_streaming_content.clear();
        self.current_reasoning.clear();
        self.streaming_buffer.clear();
        self.gb_stream_pending = false;
    }

    fn bubble(&self) -> Option<&UiMessage> {
        let id = self.streaming_message_id.as_ref()?;
        self.messages.iter().find(|item| item.id.as_ref() == Some(id))
    }

    fn bubble_paragraph_texts(&self) -> Vec<String> {
        self.bubble()
            .map(|message| message.paragraphs.clone())
            .unwrap_or_default()
    }

    fn bubble_text(&self) -> String {
        self.bubble_paragraph_texts().join("")
    }

    fn bubble_has_thinking(&self) -> bool {
        self.bubble().map(|message| message.thinking).unwrap_or(false)
    }

    fn finals(&self) -> Vec<&Persisted> {
        self.persisted
            .iter()
            .filter(|entry| entry.id.is_none())
            .collect()
    }
}

#[test]
fn stream_accumulation_keeps_uat_chunks_and_whitespace_in_bubble() {
    let mut view = ChatEnv::new();
    let chunks = ["Saldo", " ", "final.", "\n\n", "Prazo: 12 dias."];
    let mut expected = String::new();
    for chunk in chunks {
        expected.push_str(chunk);
        view.chunk(chunk, "");
        assert_eq!(
            view.current_streaming_content, expected,
            "accumulator after {chunk:?}"
        );
    }
    assert_eq!(view.streaming_buffer, expected, "streaming buffer mirrors accumulator");
    let rendered = view.bubble_paragraph_texts();
    assert_eq!(rendered.len(), 2, "blank line becomes paragraph break");
    assert_eq!(rendered[0], "Saldo final.", "first paragraph exact");
    assert_eq!(rendered[1], "Prazo: 12 dias.", "second paragraph exact");

    view.complete("");
    let finals = view.finals();
    assert_eq!(finals.len(), 1, "completion persists one settled message");
    assert_eq!(
        finals[0].content,
        "Saldo final.\n\nPrazo: 12 dias.",
        "persisted content is accumulated value"
    );
    assert_eq!(view.messages.len(), 1, "streaming bubble replaced by one settled bubble");
    let settled = view.messages[0].paragraphs.clone();
    assert_eq!(settled.len(), 2, "settled bubble keeps paragraph break");
    assert_eq!(settled[0], "Saldo final.", "settled first paragraph exact");
    assert_eq!(settled[1], "Prazo: 12 dias.", "settled second paragraph exact");
}

#[test]
fn stream_accumulation_standalone_space_reaches_bubble() {
    let mut view = ChatEnv::new();
    view.chunk("a", "");
    assert_eq!(view.current_streaming_content, "a");
    view.chunk(" ", "");
    assert_eq!(view.current_streaming_content, "a ", "trailing space accumulated");
    view.chunk("b", "");
    assert_eq!(view.current_streaming_content, "a b", "word boundary survives chunks");
    assert_eq!(view.bubble_text(), "a b", "bubble renders space");
    view.complete("");
    let finals = view.finals();
    assert_eq!(finals[0].content, "a b", "settled message keeps space");
}

#[test]
fn stream_accumulation_standalone_newline_is_kept() {
    let mut view = ChatEnv::new();
    view.chunk("line one", "");
    view.chunk("\n", "");
    assert_eq!(view.current_streaming_content, "line one\n", "newline kept in accumulator");
    view.chunk("line two", "");
    assert_eq!(
        view.current_streaming_content, "line one\nline two",
        "text after newline kept"
    );
    assert_eq!(view.bubble_text(), "line one\nline two", "bubble renders standalone newline");
    view.complete("");
    let finals = view.finals();
    assert_eq!(finals[0].content, "line one\nline two", "settled message keeps newline");
}

#[test]
fn stream_accumulation_buffers_leading_whitespace_before_bubble() {
    let mut view = ChatEnv::new();
    view.chunk(" ", "");
    view.chunk("\n\n", "");
    assert!(view.bubble().is_none(), "no bubble while stream is whitespace only");
    assert_eq!(view.current_streaming_content, " \n\n", "whitespace reaches accumulator");
    view.chunk("Saldo", "");
    assert!(view.bubble().is_some(), "bubble starts with first visible chunk");
    assert_eq!(
        view.current_streaming_content, " \n\nSaldo",
        "leading whitespace not dropped when bubble starts"
    );
}

#[test]
fn stream_accumulation_reasoning_deltas_accumulate_before_gate() {
    let mut view = ChatEnv::new();
    view.chunk("", "step");
    view.chunk("", " ");
    view.chunk("", "done");
    assert_eq!(view.current_reasoning, "step done", "reasoning keeps standalone space");
    assert!(view.bubble().is_some(), "reasoning-only stream opens bubble");
    assert!(view.bubble_has_thinking(), "thinking section rendered from accumulated reasoning");
    view.chunk("answer", "");
    assert_eq!(view.current_streaming_content, "answer", "content accumulates beside reasoning");
    assert_eq!(view.current_reasoning, "step done", "content delta leaves reasoning intact");
    view.complete("");
    let finals = view.finals();
    assert_eq!(finals[0].content, "answer", "final content uses accumulator");
    assert_eq!(finals[0].reasoning, "step done", "final reasoning uses accumulator");
}

#[test]
fn stream_accumulation_source_accumulates_before_visibility_gate() {
    let source = suite("chat/messages/70_stream.js");
    require_text(&source, "function gbAccumulateStream(data)", "accumulator entry");
    require_text(&source, "ChatState.currentStreamingContent =", "raw content accumulation");
    require_text(&source, "ChatState.currentReasoning = (ChatState.currentReasoning || \"\") + reasoning;", "raw reasoning accumulation");
    require_text(
        &source,
        "ChatState.streamingBuffer = ChatState.currentStreamingContent;",
        "buffer mirrors accumulator",
    );
    require_text(
        &source,
        "var visibleContent = (ChatState.currentStreamingContent || \"\").trim() !== \"\";",
        "visibility gate after accumulation",
    );
    require_text(
        &source,
        "if (!visibleContent && !visibleReasoning) return;",
        "whitespace-only paint gate",
    );
    require_text(
        &source,
        "var finalContent =",
        "completion uses accumulated content",
    );
    require_text(
        &source,
        "addMessage(\"bot\", completed.content, null, finalReasoning, null, messageMeta);",
        "settled message persists accumulated value",
    );
}
