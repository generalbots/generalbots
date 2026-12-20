use regex::Regex;
use serde_json::json;

use super::dom::{Action, Dom};
use super::live::{self, Block};

fn fenced(lang: &str, source: &str) -> String {
    format!("```{lang}\n{source}```")
}

fn render_live(dom: &mut Dom, container: usize, content: &str) -> Vec<Block> {
    let mut drawn = Vec::new();
    let block = live::last_block(content);
    let existing = dom.query_selector(container, ".gb-live-artifact");
    let block = match block {
        Some(block) => block,
        None => {
            if let Some(box_) = existing {
                dom.remove(box_);
            }
            return drawn;
        }
    };
    let box_ = match existing {
        Some(box_) => box_,
        None => {
            let created = dom.create_class("div", "gb-live-artifact");
            dom.append(container, created);
            created
        }
    };
    let is_svg = block.lang == "svg" || live::has_svg_root(&block.body);
    if !is_svg {
        let frame = match dom.query_selector(box_, ".gb-live-artifact-frame") {
            Some(frame) => frame,
            None => {
                let created = dom.create_class("iframe", "gb-live-artifact-frame");
                dom.append(box_, created);
                created
            }
        };
        dom.set_attr(frame, "srcdoc", &block.body);
        return drawn;
    }
    drawn.push(block);
    let root = dom.create_class("div", "gb-live-svg");
    dom.nodes[root].outer_html = drawn
        .first()
        .map(|block| block.body.clone())
        .unwrap_or_default();
    dom.append(box_, root);
    drawn
}

fn parse_marked_fence(dom: &mut Dom, content: &str) -> usize {
    let container = dom.create("div");
    let stripped = content.strip_prefix("```").unwrap_or(content);
    let (lang, after) = stripped.split_once('\n').unwrap_or(("", stripped));
    let body = after.strip_suffix("```").unwrap_or(after);
    let pre = dom.create("pre");
    let code = dom.create("code");
    dom.add_class(code, &format!("language-{}", lang.trim()));
    dom.set_text(code, body);
    dom.append(pre, code);
    dom.append(container, pre);
    container
}

fn enhance(dom: &mut Dom, container: usize) {
    let pres = dom.query_selector_all(container, "pre");
    for pre in pres {
        if dom.has_class(pre, "gb-enhanced") {
            continue;
        }
        let code = match dom.query_selector(pre, "code") {
            Some(code) => code,
            None => {
                let created = dom.create("code");
                let existing = dom.text_content(pre);
                dom.set_text(created, &existing);
                dom.append(pre, created);
                created
            }
        };
        let text = dom.text_content(code);
        if text.trim().is_empty() {
            continue;
        }
        dom.add_class(pre, "gb-enhanced");
        let lang = Regex::new(r"language-([a-zA-Z0-9_-]+)")
            .ok()
            .and_then(|re| {
                re.captures(&dom.nodes[code].class)
                    .and_then(|caps| caps.get(1).map(|m| m.as_str().to_lowercase()))
            })
            .unwrap_or_default();
        let lines = text.split('\n').count();
        let collapsible = lines > 14 || text.len() > 900;
        let body = dom.create("code");
        dom.add_class(body, "gb-code-body");
        dom.set_text(body, &text);
        let copy = dom.create_class("button", "gb-code-copy");
        dom.nodes[copy].input_type = "button".to_string();
        dom.set_text(copy, "Copy");
        dom.nodes[copy].action = Action::Copy {
            source: text.clone(),
        };
        if collapsible {
            let toggle = dom.create_class("button", "gb-code-toggle");
            dom.nodes[toggle].input_type = "button".to_string();
            dom.set_text(toggle, "Show all");
            dom.append(pre, toggle);
        }
        dom.append(pre, body);
        dom.append(pre, copy);
        dom.set_attr(pre, "data-lang", &lang);
    }
}

fn check_copy(lang_label: &str, content: &str, expected: &str) {
    let mut dom = Dom::new();
    let container = parse_marked_fence(&mut dom, content);
    enhance(&mut dom, container);
    let body = dom.query_selector(container, "pre code.gb-code-body");
    assert!(body.is_some(), "{lang_label}: enhance did not build the code body");
    let body_text = body.map(|id| dom.text_content(id)).unwrap_or_default();
    assert_eq!(
        body_text, expected,
        "{lang_label}: the code body changed the source"
    );
    let button = dom.query_selector(container, "pre .gb-code-copy");
    assert!(button.is_some(), "{lang_label}: the copy button is missing");
    let mut writes: Vec<String> = Vec::new();
    if let Some(button) = button {
        if let Action::Copy { source } = &dom.nodes[button].action {
            writes.push(source.clone());
        }
    }
    assert_eq!(
        writes.len(),
        1,
        "{lang_label}: copy did not call writeText once"
    );
    assert_eq!(
        writes.first().map(String::as_str),
        Some(expected),
        "{lang_label}: clipboard received a changed source"
    );
}

#[test]
fn chat_live_artifact_detection_matches_the_browser_regression() {
    let lines = [
        "const x = \"**raw**\";",
        "const link = \"[docs](https://example.com/a?b=1&c=2)\";",
        "const html = \"<tag>&amp;</tag>\";",
        "const svg = '<svg viewBox=\"0 0 10 10\"><circle r=\"1\"/></svg>';",
        "const entities = \"&quot; &amp; &lt; &gt; &#39;\";",
        "const accent = \"ação — café\";",
        "function quoted() {",
        "  return \"one  space\";",
        "}",
        "",
    ];
    let source = lines.join("\n");

    let js_content = fenced("js", &source);
    assert!(
        live::last_block(&js_content).is_none(),
        "a ```js fence was detected as an artifact"
    );
    assert_eq!(
        live::strip(&js_content),
        js_content,
        "a ```js fence was stripped from the answer"
    );

    let py_source = "def greet():\n    return \"**raw**\"\n";
    let py_content = fenced("python", py_source);
    assert!(
        live::last_block(&py_content).is_none(),
        "a ```python fence was detected as an artifact"
    );
    assert_eq!(
        live::strip(&py_content),
        py_content,
        "a ```python fence was stripped from the answer"
    );

    let bare_content = fenced("", "const answer = 42;\n");
    assert!(
        live::last_block(&bare_content).is_none(),
        "a language-less code fence was detected as an artifact"
    );
    assert_eq!(
        live::strip(&bare_content),
        bare_content,
        "a language-less code fence was stripped from the answer"
    );

    let mut dom = Dom::new();
    let container = dom.create("div");
    render_live(&mut dom, container, &js_content);
    assert!(
        dom.query_selector(container, ".gb-live-artifact").is_none(),
        "render built a live artifact box for a ```js fence"
    );

    check_copy("```js", &js_content, &source);
    check_copy("```python", &py_content, py_source);

    let svg_fence = fenced(
        "svg",
        "<svg viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>\n",
    );
    let svg_block = live::last_block(&svg_fence);
    assert!(
        svg_block.as_ref().map(|block| block.lang.as_str()) == Some("svg"),
        "a ```svg fence is no longer detected"
    );
    assert!(
        svg_block
            .as_ref()
            .map(|block| block.body.starts_with("<svg"))
            .unwrap_or(false),
        "the ```svg body was not captured"
    );
    assert_eq!(live::strip(&svg_fence), "", "the ```svg fence was not removed from the answer");

    let mut dom = Dom::new();
    let svg_container = dom.create("div");
    let drawn = render_live(&mut dom, svg_container, &svg_fence);
    assert!(
        dom.query_selector(svg_container, ".gb-live-artifact").is_some(),
        "a ```svg fence no longer builds the live artifact box"
    );
    assert!(
        drawn.len() == 1 && drawn[0].lang == "svg",
        "the SVG renderer did not receive the drawing"
    );

    let html_fence = fenced("html", "<!doctype html><html><body>hi</body></html>\n");
    let html_block = live::last_block(&html_fence);
    assert!(
        html_block.as_ref().map(|block| block.lang.as_str()) == Some("html"),
        "a ```html fence is no longer detected"
    );
    assert!(
        !live::strip(&html_fence).contains("<html><body>hi</body></html>"),
        "the ```html document was not removed from the answer"
    );

    let mut dom = Dom::new();
    let html_container = dom.create("div");
    render_live(&mut dom, html_container, &html_fence);
    let frame = dom.query_selector(html_container, ".gb-live-artifact-frame");
    assert!(frame.is_some(), "a ```html fence no longer builds the sandboxed frame");
    let srcdoc = frame.map(|id| dom.get_attr(id, "srcdoc")).unwrap_or_default();
    assert_eq!(
        srcdoc, "<!doctype html><html><body>hi</body></html>",
        "the HTML artifact body did not reach the frame"
    );

    let language_less_svg = fenced(
        "",
        "<svg viewBox=\"0 0 10 10\"><circle r=\"1\"/></svg>\n",
    );
    assert!(
        live::last_block(&language_less_svg)
            .map(|block| block.lang == "svg")
            .unwrap_or(false),
        "a language-less SVG fence is no longer detected"
    );

    let bare = "<svg viewBox=\"0 0 10 10\"><circle cx=\"5\" cy=\"5\" r=\"4\"/></svg>";
    assert!(
        live::last_block(bare)
            .map(|block| block.lang == "svg")
            .unwrap_or(false),
        "a bare SVG is no longer detected"
    );
    assert_eq!(live::strip(bare), "", "a bare SVG was not removed from the answer");

    let envelope = json!({"svg": bare}).to_string();
    assert!(
        live::last_block(&envelope)
            .map(|block| block.lang == "svg")
            .unwrap_or(false),
        "a JSON artifact envelope is no longer detected"
    );
    assert_eq!(
        live::strip(&envelope),
        "",
        "a JSON artifact envelope was not removed from the answer"
    );
}
