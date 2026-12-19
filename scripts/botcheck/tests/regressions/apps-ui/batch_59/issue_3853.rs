use crate::apps_ui::batch_59::folder_root::chat_model::{render_markdown, strip_markdown_blocks};
use crate::apps_ui::batch_59::folder_root::support::{between, require_absent, require_match, require_text, suite};

const FIXTURE: &str = "Resumo.\n\n- Departamento financeiro deve reter o pagamento.\n- Cargo responsável: gerente.";

const LABELS: [&str; 6] = [
    "Setor: financeiro",
    "Departamento: financeiro — retenção imediata",
    "Cargo: gerente responsável",
    "Seção: compras",
    "Enfermaria: ala norte",
    "Administração: central",
];

fn all_labels() -> String {
    let mut out = String::from("Resumo:\n");
    let items: Vec<String> = LABELS
        .iter()
        .map(|label| format!("- {label}"))
        .collect();
    out.push_str(&items.join("\n"));
    out.push_str("\n- Ação: [abrir o procedimento](https://example.org/procedimento)");
    out
}

fn count_occurrences(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

#[test]
fn source_removes_sector_word_deletion_and_shares_prefilter() {
    let render = suite("chat/chat-render.js");
    require_match(&render, r"function normalizeRamalSpacing\(content\)", "ramal normalizer");
    require_text(
        &render,
        r#"return content.replace(/Ramal(\d)/g, "Ramal $1");"#,
        "only Ramal spacing normalized",
    );
    let body = between(
        &render,
        "function stripMarkdownBlocks(content) {",
        "function stripLiveArtifactBlock",
    );
    require_text(&body, "stripThinkTags(content)", "think tags only removed");
    require_text(&body, "normalizeRamalSpacing(cleanContent)", "ramal spacing kept");
    require_match(
        &body,
        r"if \(hasHtmlTags\) \{\s*return cleanContent;\s*\}",
        "HTML branch kept intact",
    );
    require_absent(&render, r"stripSectorInfo", "sector-word deletion helper stays gone");
    require_absent(&render, r"Setor\|Departamento\|Cargo", "sector-word deletion regex stays gone");

    let stream = suite("chat/messages/70_stream.js");
    require_match(
        &stream,
        r"stripMarkdownBlocks\s*\(",
        "streaming renderer shares pre-filter",
    );
    let message = suite("chat/messages/50_message_b.js");
    require_match(
        &message,
        r"stripMarkdownBlocks\s*\(",
        "completed renderer shares pre-filter",
    );
}

#[test]
fn issue_fixture_keeps_summary_and_both_action_items() {
    let clean = strip_markdown_blocks(FIXTURE);
    assert_eq!(clean, FIXTURE, "pre-filter changed the pt-BR answer");
    let html = render_markdown(&clean);
    assert!(html.contains("<p>Resumo.</p>"), "summary paragraph missing: {html}");
    assert!(html.contains("<ul>"), "semantic list missing: {html}");
    assert!(
        html.contains("<li>Departamento financeiro deve reter o pagamento.</li>"),
        "Departamento action item dropped: {html}"
    );
    assert!(
        html.contains("<li>Cargo responsável: gerente.</li>"),
        "Cargo action item dropped: {html}"
    );
    assert_eq!(count_occurrences(&html, "<li>"), 2, "exactly two list items");
    assert!(!html.contains("<p>.</p>"), "no empty punctuation paragraph");
}

#[test]
fn every_portuguese_label_survives_colon_em_dash_no_period_and_link() {
    let source = all_labels();
    let clean = strip_markdown_blocks(&source);
    assert_eq!(clean, source, "pre-filter changed a labelled action list");
    let html = render_markdown(&clean);
    for label in LABELS {
        assert!(clean.contains(label), "lost label in clean text: {label}");
        assert!(html.contains(label), "lost rendered label: {label}");
    }
    assert!(html.contains("retenção imediata"), "em dash action truncated");
    assert!(
        html.contains(r#"<a href="https://example.org/procedimento">"#),
        "Markdown link dropped: {html}"
    );
    assert_eq!(count_occurrences(&html, "<li>"), 7, "expected seven list items");
}

#[test]
fn html_branch_keeps_the_same_action_items() {
    let answer = [
        "<p>Resumo.</p>",
        "<ul>",
        "<li>Departamento financeiro deve reter o pagamento.</li>",
        "<li>Cargo responsável: gerente.</li>",
        "</ul>",
    ]
    .join("\n");
    let clean = strip_markdown_blocks(&answer);
    assert_eq!(clean, answer, "HTML branch rewrote answer");
    assert!(clean.contains("Departamento financeiro"), "lost Departamento in HTML branch");
    assert!(clean.contains("Cargo responsável"), "lost Cargo in HTML branch");
}
