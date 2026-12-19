use super::*;

fn malicious_doc(file_path: &str, collection_name: &str) -> KbDocumentRow {
    KbDocumentRow {
        id: "test-id".to_string(),
        file_path: file_path.to_string(),
        collection_name: collection_name.to_string(),
        metadata: None,
    }
}

#[test]
fn closing_script_tag_cannot_break_out() {
    let html =
        render_citations_html(&[malicious_doc("x</script><img onerror=alert(1)>", "notes")]);
    assert!(
        !html.contains("</script><img"),
        "raw breakout sequence leaked: {html}"
    );
    assert!(
        !html[..html.len() - "</script>".len()].contains("</script>"),
        "an inner </script> closed the element early: {html}"
    );
    assert!(html.contains("\\u003c/script\\u003e"));
}

#[test]
fn img_onerror_cannot_break_out() {
    let literal = js_string_literal("<img src=x onerror=alert(1)>");
    assert!(!literal.contains('<'), "raw '<' leaked: {literal}");
    assert!(!literal.contains('>'), "raw '>' leaked: {literal}");
    assert!(literal.contains("\\u003cimg src=x onerror=alert(1)\\u003e"));
}

#[test]
fn quotes_are_valid_js_string_literal() {
    let literal = js_string_literal("say \"hi\" and 'bye' & <tag>");
    assert!(literal.starts_with('"') && literal.ends_with('"'));
    assert!(
        literal.contains("\\\""),
        "quotes were not escaped: {literal}"
    );
    assert!(
        literal.contains("\\u0026"),
        "ampersand not escaped: {literal}"
    );
    assert!(!literal.contains('<') && !literal.contains('>'));
}

#[test]
fn line_separators_are_escaped() {
    let literal = js_string_literal("a\u{2028}b\u{2029}c");
    assert!(
        !literal.contains('\u{2028}'),
        "raw U+2028 leaked: {literal}"
    );
    assert!(
        !literal.contains('\u{2029}'),
        "raw U+2029 leaked: {literal}"
    );
    assert!(literal.contains("\\u2028"));
    assert!(literal.contains("\\u2029"));
}

#[test]
fn full_pipeline_from_db_fields_is_safe() {
    let docs = [
        malicious_doc("../../</script><svg onload=alert(1)>", "col\"&<x>\u{2028}"),
        malicious_doc("normal.txt", "safe"),
    ];
    let html = render_citations_html(&docs);
    let script_body_end = html.rfind("</script>").unwrap_or(html.len());
    let script_body = &html[..script_body_end];
    // The wrapper's own `<script>` opening tag is expected; what matters
    // is that no DB-sourced literal `<`, `>` or `</script>` survives.
    for dangerous in ["</script>", "<svg", "<img"] {
        assert!(
            !script_body.contains(dangerous),
            "DB text broke out of script body via {dangerous}: {html}"
        );
    }
    assert!(
        !script_body.contains("&"),
        "raw ampersand in script body: {html}"
    );
    assert!(!script_body.contains('\u{2028}'));
    assert!(!script_body.contains('\u{2029}'));
}

#[cfg(test)]
mod sources_tests {
    use super::super::*;

    #[test]
    fn all_categories_skip_the_collection_filter() {
        let (sql, bind) = sources_query("all", " AND bot_id = 'x'");
        assert!(!sql.contains("collection_name ILIKE"));
        assert!(sql.contains("bot_id = 'x'"));
        assert!(bind.is_none());

        let (empty_sql, empty_bind) = sources_query("", "");
        assert!(!empty_sql.contains("collection_name ILIKE"));
        assert!(empty_bind.is_none());
    }

    #[test]
    fn knowledge_aliases_list_the_whole_knowledge_base() {
        for category in ["kb", "Knowledge"] {
            let (sql, bind) = sources_query(category, " AND bot_id = 'x'");
            assert!(!sql.contains("collection_name ILIKE"), "{category}");
            assert!(sql.contains("bot_id = 'x'"), "{category}");
            assert!(bind.is_none(), "{category}");
        }
    }

    #[test]
    fn the_web_category_lists_documents_that_carry_a_url() {
        let (sql, bind) = sources_query("Web", " AND bot_id = 'x'");
        assert!(sql.contains("metadata ? 'url'"));
        assert!(sql.contains("metadata ? 'source_url'"));
        assert!(sql.contains("metadata ? 'href'"));
        assert!(sql.contains("bot_id = 'x'"));
        assert!(bind.is_none());
    }

    #[test]
    fn the_documents_category_lists_non_web_sources() {
        for category in ["docs", "Documents"] {
            let (sql, bind) = sources_query(category, " AND bot_id = 'x'");
            assert!(!sql.contains("collection_name ILIKE"), "{category}");
            assert!(sql.contains("NOT COALESCE"), "{category}");
            assert!(sql.contains("metadata ? 'url'"), "{category}");
            assert!(sql.contains("bot_id = 'x'"), "{category}");
            assert!(bind.is_none(), "{category}");
        }
    }

    #[test]
    fn a_collection_category_filters_on_the_collection_name() {
        let (sql, bind) = sources_query("contracts", " AND bot_id = 'x'");
        assert!(sql.contains("collection_name ILIKE $1"));
        assert!(sql.contains("bot_id = 'x'"));
        assert_eq!(bind.as_deref(), Some("%contracts%"));
    }
}
