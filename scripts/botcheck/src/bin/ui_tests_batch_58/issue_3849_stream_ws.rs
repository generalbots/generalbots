use super::stream_dom::{once, paragraphs, Dom, NodeKind};
use super::support::{require_text, suite};

#[test]
fn stream_ws_space_grows_same_text_node() {
    let mut dom = Dom::new();
    let host = dom.host();
    dom.render(host, "", "a");
    let node = dom.nodes[host].children[0];
    assert_eq!(dom.nodes[node].kind, NodeKind::Text, "first delta is text node");
    assert_eq!(dom.nodes[node].text, "a");
    dom.render(host, "", "a ");
    assert_eq!(dom.nodes[host].children.len(), 1, "space delta adds no extra node");
    assert_eq!(dom.nodes[host].children[0], node, "space delta keeps text node");
    assert_eq!(dom.nodes[node].text, "a ", "trailing space preserved on node");
    dom.render(host, "", "a b");
    assert_eq!(dom.nodes[host].children[0], node, "later delta keeps same node");
    assert_eq!(dom.text_content(host), "a b", "word boundary survives chunks");
}

#[test]
fn stream_ws_newline_chunks_keep_every_blank_line() {
    let mut dom = Dom::new();
    let host = dom.host();
    let mut seen = Vec::new();
    for buffer in ["a", "a\n", "a\n\n", "a\n\nb"] {
        dom.render(host, "", buffer);
        seen.push(dom.text_content(host));
    }
    assert_eq!(
        seen,
        vec![
            "a".to_string(),
            "a\n".to_string(),
            "a\n\n".to_string(),
            "a\n\nb".to_string()
        ]
    );
    assert_eq!(dom.nodes[host].children.len(), 1, "one text run, not dropped fragments");
}

#[test]
fn stream_ws_issue_example_renders_two_paragraphs_under_chunks() {
    let mut dom = Dom::new();
    let host = dom.host();
    dom.render(host, "", &paragraphs("Saldo"));
    dom.render(host, "", &paragraphs("Saldo "));
    let first = dom.find_tag(host, "p").unwrap_or_else(|| { assert!(false, "first paragraph rendered"); unreachable!() });
    assert_eq!(dom.text_content(first), "Saldo ", "standalone space kept in paragraph");
    dom.render(host, "", &paragraphs("Saldo final."));
    assert_eq!(dom.find_all_tag(host, "p").len(), 1, "still one paragraph");
    assert_eq!(
        dom.text_content(dom.find_tag(host, "p").unwrap_or_else(|| { assert!(false, "paragraph"); unreachable!() })),
        "Saldo final.",
        "sentence completes"
    );
    dom.render(host, "", &paragraphs("Saldo final.\n\n"));
    assert_eq!(dom.find_all_tag(host, "p").len(), 1, "empty tail adds no paragraph");
    let text = "Saldo final.\n\nPrazo: 12 dias.";
    dom.render(host, "", &paragraphs(text));
    let rendered = dom.find_all_tag(host, "p");
    assert_eq!(rendered.len(), 2, "two paragraphs after blank line");
    assert_eq!(dom.text_content(rendered[0]), "Saldo final.", "first paragraph exact");
    assert_eq!(dom.text_content(rendered[1]), "Prazo: 12 dias.", "second paragraph exact");
    let (control, control_host) = once("", &paragraphs(text));
    assert_eq!(dom.inner_html(host), control.inner_html(control_host));
}

#[test]
fn stream_ws_single_character_deltas_match_one_shot_render() {
    let text = "Saldo final.\n\nPrazo: 12 dias.";
    let (control, control_host) = once("", &paragraphs(text));
    let expected = control.inner_html(control_host);
    let mut dom = Dom::new();
    let host = dom.host();
    let mut buffer = String::new();
    for character in text.chars() {
        buffer.push(character);
        dom.render(host, "", &paragraphs(&buffer));
    }
    assert_eq!(dom.inner_html(host), expected, "single-character deltas");

    let chars: Vec<char> = text.chars().collect();
    for k in 0..=chars.len() {
        let prefix: String = chars[..k].iter().collect();
        let mut split = Dom::new();
        let split_host = split.host();
        split.render(split_host, "", &paragraphs(&prefix));
        split.render(split_host, "", &paragraphs(text));
        assert_eq!(split.inner_html(split_host), expected, "split at {k}");
    }
}

#[test]
fn stream_ws_leading_trailing_and_crlf_whitespace_stay_verbatim() {
    let mut dom = Dom::new();
    let host = dom.host();
    dom.render(host, "", "  a  ");
    assert_eq!(dom.text_content(host), "  a  ", "leading/trailing spaces kept");
    dom.render(host, "", "  a  \r\n\r\nb");
    assert_eq!(dom.text_content(host), "  a  \r\n\r\nb", "CRLF and spaces kept");
}

#[test]
fn stream_ws_indented_code_keeps_padding_and_node_identity() {
    let mut dom = Dom::new();
    let host = dom.host();
    let code = "<pre><code>  keep\n  me </code></pre>";
    dom.render(host, "", code);
    let pre = dom.find_tag(host, "pre").unwrap_or_else(|| { assert!(false, "code block rendered"); unreachable!() });
    assert_eq!(dom.text_content(pre), "  keep\n  me ", "indentation kept");
    dom.render(host, "", &format!("{code}<p>after</p>"));
    let kept = dom.find_tag(host, "pre").unwrap_or_else(|| { assert!(false, "code block still rendered"); unreachable!() });
    assert_eq!(kept, pre, "code block node preserved");
    assert_eq!(dom.text_content(kept), "  keep\n  me ", "indentation kept after append");
}

#[test]
fn stream_ws_whitespace_body_flush_is_idempotent_and_keeps_trailing_newline() {
    let mut dom = Dom::new();
    let host = dom.host();
    dom.render(host, "", "<p>a</p>\n<p>b</p>");
    let before = dom.inner_html(host);
    dom.render(host, "", "<p>a</p>\n<p>b</p>");
    assert_eq!(dom.inner_html(host), before, "identical flush is a no-op");
    dom.render(host, "", "<p>a</p>\n<p>b</p>\n");
    assert_eq!(dom.nodes[host].children.len(), 4, "trailing newline text node kept once");
    let (control, control_host) = once("", "<p>a</p>\n<p>b</p>\n");
    assert_eq!(
        dom.inner_html(host),
        control.inner_html(control_host),
        "trailing separator matches one-shot render"
    );
}

#[test]
fn stream_ws_thinking_prefix_and_whitespace_body_coexist() {
    let prefix = "<details class=\"thinking-section\"><summary>T</summary></details>";
    let mut dom = Dom::new();
    let host = dom.host();
    dom.render(host, prefix, "a\n");
    let details = dom.find_tag(host, "details").unwrap_or_else(|| { assert!(false, "thinking prefix rendered"); unreachable!() });
    dom.render(host, prefix, "<p>a</p>\n<p>b</p>");
    assert_eq!(
        dom.find_tag(host, "details").unwrap_or_else(|| { assert!(false, "details kept"); unreachable!() }),
        details,
        "prefix node kept"
    );
    assert_eq!(dom.find_all_tag(host, "p").len(), 2, "body paragraphs rendered");
    let (control, control_host) = once(prefix, "<p>a</p>\n<p>b</p>");
    assert_eq!(dom.inner_html(host), control.inner_html(control_host));
}

#[test]
fn stream_ws_reconciler_source_syncs_and_keeps_prefix() {
    let source = suite("chat/messages/70a_stream_reconcile.js");
    require_text(&source, "function gbStreamSyncTextNode(current, desired)", "text node sync helper");
    require_text(&source, "function gbStreamReconcileNodes(container, current, desired, anchor)", "node reconciler");
    require_text(&source, "function reconcileStreamingContent(container, prefixHtml, bodyHtml)", "streaming entry");
    require_text(&source, "current.nodeValue = value;", "in-place text update");
    require_text(&source, "__gbStreamPrefixCount", "prefix count memo");
    require_text(&source, "gbStreamRestoreSelection(container, selection);", "selection restored");
}
