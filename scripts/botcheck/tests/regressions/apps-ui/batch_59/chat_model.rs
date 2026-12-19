use crate::apps_ui::batch_59::folder_root::support::regex;

pub fn strip_think_tags(content: &str) -> String {
    regex(r"(?i)\x3cthink[\s\S]*?(?:\x3c/think\x3e|$)")
        .replace_all(content, "")
        .into_owned()
}

pub fn normalize_ramal_spacing(content: &str) -> String {
    regex(r"Ramal(\d)").replace_all(content, "Ramal $1").into_owned()
}

pub fn strip_markdown_blocks(content: &str) -> String {
    let mut clean = strip_think_tags(content);
    clean = normalize_ramal_spacing(&clean);
    clean = regex(r"(?i)(^|\n)```(?:markdown|md|text|plain)\s*\n([\s\S]*?)\n?```\s*(\n|$)")
        .replace_all(&clean, "${1}${2}${3}")
        .into_owned();
    clean = regex(r"(?i)^```(?:(?:html|xml|markdown|md|text|plain)\s*\n|\n)")
        .replace(&clean, "")
        .into_owned();
    clean = regex(r"(?i)\n?```\s*$").replace(&clean, "").into_owned();
    if regex(r"(?i)</?[a-zA-Z][^>]*>|<!--|-->").is_match(&clean) {
        return clean;
    }
    if let Some(captures) =
        regex(r"(?i)^```(?:html|xml|markdown|md|text|plain)?\s*\n([\s\S]+?)\n?```$").captures(&clean)
    {
        if let Some(body) = captures.get(1) {
            return body.as_str().to_string();
        }
    }
    clean
}

fn transform_outside_code(html: &str, transform: &dyn Fn(&str) -> String) -> String {
    let code_re = regex(r"(?i)<pre\b[\s\S]*?</pre>|<code\b[\s\S]*?</code>");
    let mut blocks: Vec<String> = Vec::new();
    let mut parked = String::new();
    let mut last = 0usize;
    for found in code_re.find_iter(html) {
        parked.push_str(&html[last..found.start()]);
        blocks.push(found.as_str().to_string());
        parked.push_str(&format!("\u{0}CODE{}\u{0}", blocks.len() - 1));
        last = found.end();
    }
    parked.push_str(&html[last..]);
    let transformed = transform(&parked);
    let placeholder_re = regex("\u{0}CODE(\\d+)\u{0}");
    let mut restored = String::new();
    let mut cursor = 0usize;
    for found in placeholder_re.captures_iter(&transformed) {
        let Some(whole) = found.get(0) else {
            continue;
        };
        restored.push_str(&transformed[cursor..whole.start()]);
        let index = found
            .get(1)
            .and_then(|value| value.as_str().parse::<usize>().ok());
        match index.and_then(|value| blocks.get(value)) {
            Some(block) => restored.push_str(block),
            None => restored.push_str(whole.as_str()),
        }
        cursor = whole.end();
    }
    restored.push_str(&transformed[cursor..]);
    restored
}

pub fn normalize_hard_breaks(html: &str) -> String {
    transform_outside_code(html, &|prose| {
        let blocks = "p|h[1-6]|li|ul|ol|blockquote|table|thead|tbody|tfoot|tr|td|th|div|pre|hr|section|details|summary|figure|figcaption|dl|dt|dd";
        let mut out = regex(&format!(r"(?i)(</(?:{blocks})>)\s*<br\s*/?>"))
            .replace_all(prose, "${1}")
            .into_owned();
        out = regex(&format!(r"(?i)<br\s*/?>\s*(</?(?:{blocks})\b)"))
            .replace_all(&out, "${1}")
            .into_owned();
        out = regex(&format!(r"(?i)(<(?:{blocks})\b[^>]*>)\s*<br\s*/?>"))
            .replace_all(&out, "${1}")
            .into_owned();
        out
    })
}

pub fn inline_markdown(value: &str) -> String {
    let mut out = regex(r"\[([^\]]+)\]\((https?://[^)\s]+)\)")
        .replace_all(value, r#"<a href="$2">$1</a>"#)
        .into_owned();
    out = regex(r"\*\*([^*]+)\*\*")
        .replace_all(&out, "<strong>$1</strong>")
        .into_owned();
    out = regex(r"`([^`]+)`")
        .replace_all(&out, "<code>$1</code>")
        .into_owned();
    out
}

fn render_lines(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for (index, raw) in lines.iter().enumerate() {
        let mut line = raw.trim_end_matches('\r');
        let hard = line.ends_with("  ") || line.ends_with('\\');
        if hard {
            line = if line.ends_with("  ") {
                &line[..line.len() - 2]
            } else {
                &line[..line.len() - 1]
            };
        }
        out.push_str(&inline_markdown(line));
        if index + 1 < lines.len() {
            out.push_str(if hard { "<br>" } else { "\n" });
        }
    }
    out
}

pub fn render_markdown(source: &str) -> String {
    let trimmed_source = source.trim();
    if trimmed_source.is_empty() {
        return String::new();
    }
    if trimmed_source.starts_with('<') {
        return source.to_string();
    }
    let lines: Vec<String> = source
        .split('\n')
        .map(|line| line.trim_end_matches('\r').to_string())
        .collect();
    let mut out = String::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut index = 0usize;
    while index < lines.len() {
        let line = lines[index].clone();
        if line.trim().is_empty() {
            if !paragraph.is_empty() {
                out.push_str(&format!("<p>{}</p>", render_lines(&paragraph)));
                paragraph.clear();
            }
            index += 1;
            continue;
        }
        if line.starts_with("```") {
            if !paragraph.is_empty() {
                out.push_str(&format!("<p>{}</p>", render_lines(&paragraph)));
                paragraph.clear();
            }
            let mut body: Vec<String> = Vec::new();
            index += 1;
            while index < lines.len() && !lines[index].starts_with("```") {
                body.push(lines[index].clone());
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            let joined = format!("{}\n", body.join("\n"));
            out.push_str(&format!("<pre><code>{joined}</code></pre>"));
            continue;
        }
        if line.starts_with("- ") {
            if !paragraph.is_empty() {
                out.push_str(&format!("<p>{}</p>", render_lines(&paragraph)));
                paragraph.clear();
            }
            let mut items: Vec<String> = Vec::new();
            while index < lines.len() && lines[index].starts_with("- ") {
                let mut content_lines: Vec<String> = vec![lines[index][2..].trim_start().to_string()];
                index += 1;
                while index < lines.len()
                    && !lines[index].starts_with("- ")
                    && !lines[index].trim().is_empty()
                    && (lines[index].starts_with(' ') || lines[index].starts_with('\t'))
                {
                    content_lines.push(lines[index].trim_start().to_string());
                    index += 1;
                }
                items.push(format!("<li>{}</li>", render_lines(&content_lines)));
            }
            out.push_str(&format!("<ul>{}</ul>", items.join("")));
            continue;
        }
        paragraph.push(line);
        index += 1;
    }
    if !paragraph.is_empty() {
        out.push_str(&format!("<p>{}</p>", render_lines(&paragraph)));
    }
    out
}

pub fn render_chat_html(source: &str) -> String {
    let clean = strip_markdown_blocks(source);
    let marked = render_markdown(&clean);
    normalize_hard_breaks(&marked)
}

pub fn split_blocks(html: &str) -> Vec<String> {
    let pattern = r"(?is)<p\b[^>]*>[\s\S]*?</p>|<ul\b[^>]*>[\s\S]*?</ul>|<ol\b[^>]*>[\s\S]*?</ol>|<blockquote\b[^>]*>[\s\S]*?</blockquote>|<pre\b[^>]*>[\s\S]*?</pre>|<h[1-6]\b[^>]*>[\s\S]*?</h[1-6]>";
    regex(pattern)
        .find_iter(html)
        .map(|found| found.as_str().to_string())
        .collect()
}

pub fn has_strong(html: &str) -> bool {
    regex(r"(?i)<strong\b[^>]*>").is_match(html)
}

pub struct BlockNode {
    pub id: usize,
    pub html: String,
}

pub struct StreamView {
    pub nodes: Vec<BlockNode>,
    next_id: usize,
    pub original_content: String,
}

impl StreamView {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            next_id: 1,
            original_content: String::new(),
        }
    }

    pub fn update(&mut self, content: &str) {
        self.original_content = content.to_string();
        let rendered = render_chat_html(content);
        let desired = split_blocks(&rendered);
        let mut common = 0usize;
        while common < self.nodes.len()
            && common < desired.len()
            && self.nodes[common].html == desired[common]
        {
            common += 1;
        }
        self.nodes.truncate(common);
        for block in desired.into_iter().skip(common) {
            let id = self.next_id;
            self.next_id += 1;
            self.nodes.push(BlockNode { id, html: block });
        }
    }

    pub fn html(&self) -> String {
        self.nodes.iter().map(|node| node.html.as_str()).collect()
    }

    pub fn paragraphs(&self) -> Vec<&BlockNode> {
        self.nodes
            .iter()
            .filter(|node| node.html.starts_with("<p"))
            .collect()
    }
}

pub fn line_break_between(html: &str, first: &str, second: &str) -> bool {
    let re = regex(r"(?i)<br\s*/?>");
    let Some(found) = re.find(html) else {
        return false;
    };
    let before = regex(r"<[^>]+>")
        .replace_all(&html[..found.start()], "")
        .trim()
        .to_string();
    let after = regex(r"<[^>]+>")
        .replace_all(&html[found.end()..], "")
        .trim()
        .to_string();
    before == first && after == second && !html.contains(&format!("{first}{second}"))
}

pub fn assert_line_break_between(html: &str, first: &str, second: &str, label: &str) {
    assert!(
        line_break_between(html, first, second),
        "{label}: expected {first:?}<br>{second:?} in {html:?}"
    );
}
