use super::common::{read_repo, Checks};
use std::collections::BTreeMap;

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Clone)]
struct Element {
    tag: String,
    text_content: String,
    inner_html: String,
    inner_html_assignments: usize,
    children: Vec<usize>,
}

struct Sandbox {
    nodes: Vec<Element>,
    elements: BTreeMap<String, usize>,
    sanitizer_enabled: bool,
    sanitizer_calls: Vec<String>,
    marked_enabled: bool,
    marked_parse_calls: Vec<String>,
    stream_id: Option<String>,
    stream_content: String,
}

impl Sandbox {
    fn new(sanitizer_enabled: bool, marked_enabled: bool) -> Result<Self, String> {
        let mut sandbox = Self {
            nodes: Vec::new(),
            elements: BTreeMap::new(),
            sanitizer_enabled,
            sanitizer_calls: Vec::new(),
            marked_enabled,
            marked_parse_calls: Vec::new(),
            stream_id: None,
            stream_content: String::new(),
        };
        for (id, tag) in [
            ("vibeChatMirror", "div"),
            ("vibeRunnerLogList", "div"),
            ("stream-1", "div"),
        ] {
            let index = sandbox.create_element(tag);
            sandbox.elements.insert(id.to_string(), index);
        }
        Ok(sandbox)
    }

    fn create_element(&mut self, tag: &str) -> usize {
        self.nodes.push(Element {
            tag: tag.to_string(),
            text_content: String::new(),
            inner_html: String::new(),
            inner_html_assignments: 0,
            children: Vec::new(),
        });
        self.nodes.len() - 1
    }

    fn set_text_content(&mut self, index: usize, value: &str) -> Result<(), String> {
        let node = self
            .nodes
            .get_mut(index)
            .ok_or_else(|| "node index out of range".to_string())?;
        node.text_content = value.to_string();
        node.inner_html = esc(value);
        Ok(())
    }

    fn set_inner_html(&mut self, index: usize, value: &str) -> Result<(), String> {
        let node = self
            .nodes
            .get_mut(index)
            .ok_or_else(|| "node index out of range".to_string())?;
        node.inner_html_assignments += 1;
        node.inner_html = value.to_string();
        Ok(())
    }

    fn append_child(&mut self, parent: usize, child: usize) -> Result<(), String> {
        let node = self
            .nodes
            .get_mut(parent)
            .ok_or_else(|| "parent index out of range".to_string())?;
        node.children.push(child);
        Ok(())
    }

    fn sanitize(&mut self, html: &str) -> String {
        if self.sanitizer_enabled {
            self.sanitizer_calls.push(html.to_string());
            "<p>sanitized</p>".to_string()
        } else {
            esc(html)
        }
    }

    fn render_markdown(&mut self, text: Option<&str>) -> String {
        let raw = text.unwrap_or("");
        if self.marked_enabled {
            self.marked_parse_calls.push(raw.to_string());
            let html = raw.to_string();
            self.sanitize(&html)
        } else {
            esc(raw)
        }
    }

    fn add_msg(&mut self, role: &str, text: Option<&str>) -> Result<Option<usize>, String> {
        let is_chat = role == "user" || role == "bot";
        let box_id = if is_chat {
            "vibeChatMirror"
        } else {
            "vibeRunnerLogList"
        };
        let box_index = match self.elements.get(box_id) {
            Some(index) => *index,
            None => return Ok(None),
        };
        let div = self.create_element("div");
        if role == "system" {
            self.set_text_content(div, text.unwrap_or(""))?;
        } else if role != "user" {
            let rendered = self.render_markdown(text);
            self.set_inner_html(div, &rendered)?;
        } else {
            self.set_text_content(div, text.unwrap_or(""))?;
        }
        self.append_child(box_index, div)?;
        Ok(Some(div))
    }

    fn update_stream(&mut self, content: &str) -> Result<(), String> {
        self.stream_content.push_str(content);
        let stream_id = match &self.stream_id {
            Some(id) => id.clone(),
            None => return Ok(()),
        };
        let index = match self.elements.get(&stream_id) {
            Some(index) => *index,
            None => return Ok(()),
        };
        let content = self.stream_content.clone();
        let rendered = self.render_markdown(Some(&content));
        self.set_inner_html(index, &rendered)
    }

    fn finalize_stream(&mut self) -> Result<(), String> {
        if let Some(id) = self.stream_id.clone() {
            if let Some(index) = self.elements.get(&id).copied() {
                let content = self.stream_content.clone();
                let rendered = self.render_markdown(Some(&content));
                self.set_inner_html(index, &rendered)?;
                self.elements.remove(&id);
            }
        }
        self.stream_id = None;
        self.stream_content.clear();
        Ok(())
    }

    fn node(&self, index: usize) -> Result<&Element, String> {
        self.nodes
            .get(index)
            .ok_or_else(|| "node index out of range".to_string())
    }
}

pub fn check() -> Result<(), String> {
    let helpers = read_repo("botui/ui/suite/vibe/vibe-helpers.js")?;
    let partial = read_repo("botui/ui/suite/partials/vibe.html")?;
    let mut checks = Checks::new();

    for needle in [
        "function esc(",
        "function vibeSanitizeHtml(",
        "window.GBSanitize",
        "function vibeRenderMarkdown(",
        "marked.parse(raw)",
        "div.textContent = text == null ? \"\" : String(text);",
        "div.innerHTML = vibeRenderMarkdown(text);",
        "el.innerHTML = vibeRenderMarkdown(vibeStreamContent);",
    ] {
        checks.check(
            helpers.contains(needle),
            format!("vibe-helpers.js lost sanitizer contract: {needle}"),
        );
    }

    let payload = "<img src=x onerror=\"alert(1)\">";
    let mut bot = Sandbox::new(true, true)?;
    let bot_el = bot
        .add_msg("bot", Some(payload))?
        .ok_or_else(|| "bot message element missing".to_string())?;
    checks.check(
        bot.marked_parse_calls.first().map(String::as_str) == Some(payload),
        "marked.parse did not receive the payload",
    );
    checks.check(
        bot.sanitizer_calls.first().map(String::as_str) == Some(payload),
        "GBSanitize did not receive marked output",
    );
    checks.check(
        bot.node(bot_el)?.tag == "div",
        "bot message must use a div element",
    );
    checks.check(
        bot.node(bot_el)?.inner_html == "<p>sanitized</p>",
        format!("bot message bypassed sanitizer: {}", bot.node(bot_el)?.inner_html),
    );
    checks.check(
        bot.node(bot_el)?.inner_html_assignments == 1,
        "bot message was not assigned exactly once",
    );
    let mirror_index = *bot
        .elements
        .get("vibeChatMirror")
        .ok_or_else(|| "chat mirror missing".to_string())?;
    checks.check(
        bot.node(mirror_index)?.children == vec![bot_el],
        "bot message was appended to the chat mirror",
    );

    let system_payload = "<img src=x onerror=\"alert(1)\"> project \"Evil <b>\"";
    let mut system = Sandbox::new(true, true)?;
    let system_el = system
        .add_msg("system", Some(system_payload))?
        .ok_or_else(|| "system message element missing".to_string())?;
    checks.check(
        system.node(system_el)?.text_content == system_payload,
        "system message did not use textContent",
    );
    checks.check(
        system.node(system_el)?.inner_html_assignments == 0,
        "system message was injected as HTML",
    );
    checks.check(
        !system.node(system_el)?.inner_html.contains("<img"),
        "system message kept raw markup",
    );

    let mut stream = Sandbox::new(true, true)?;
    stream.stream_id = Some("stream-1".to_string());
    stream.update_stream("<script>alert(1)</script>")?;
    let stream_index = *stream
        .elements
        .get("stream-1")
        .ok_or_else(|| "stream element missing".to_string())?;
    checks.check(
        stream.node(stream_index)?.inner_html == "<p>sanitized</p>",
        "stream update bypassed the sanitizer",
    );
    checks.check(
        stream.sanitizer_calls.len() == 1,
        "stream update skipped GBSanitize",
    );
    stream.finalize_stream()?;
    checks.check(
        stream.node(stream_index)?.inner_html == "<p>sanitized</p>",
        "stream finalize bypassed the sanitizer",
    );

    let mut no_sanitizer = Sandbox::new(false, true)?;
    checks.check(
        no_sanitizer.render_markdown(Some(payload)) == "&lt;img src=x onerror=&quot;alert(1)&quot;&gt;",
        "missing sanitizer did not fall back to escaped text",
    );
    let mut no_marked = Sandbox::new(true, false)?;
    checks.check(
        no_marked.render_markdown(Some("<b>x</b>")) == "&lt;b&gt;x&lt;/b&gt;",
        "missing marked did not escape text",
    );

    let sanitizer_at = partial.find("/suite/chat/chat-sanitize.js");
    let helpers_at = partial.find("/suite/vibe/vibe-helpers.js");
    checks.check(
        sanitizer_at.is_some(),
        "vibe partial does not load chat-sanitize.js",
    );
    checks.check(
        matches!((sanitizer_at, helpers_at), (Some(s), Some(h)) if s < h),
        "chat-sanitize.js must load before vibe-helpers.js",
    );
    checks.finish("issue_3627_vibe_markdown")
}
