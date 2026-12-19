use super::layout_geometry::*;
use super::layout_pages::*;
use super::layout_paginate::*;
use super::layout_rules::*;
use super::support::{count_matches, find_index, require_text, suite};
use serde_json::json;

fn fixture_fields() -> Fields {
    Fields {
        title: "Title".to_string(),
        author: "Author".to_string(),
        date: "Date".to_string(),
    }
}

fn paginate_fixture(
    lines: &[Line],
    sections: Option<&[Section]>,
    fields: Option<&Fields>,
) -> PaginateResult {
    paginate_input(lines, None, sections, fields, None)
}

#[test]
fn layout_pagination_splits_fixed_list_without_overflow() {
    let lines = fixed_lines(70, "p");
    let fields = fixture_fields();
    let result = paginate_fixture(&lines, None, Some(&fields));
    assert_eq!(result.total_pages, 3);
    assert_eq!(result.section_count, 1);
    for page in &result.pages {
        assert!(used(Some(page)) <= capacity(Some(&page.geometry)) + 0.5);
        for item in &page.boxes {
            let last = page.geometry.cols.len().saturating_sub(1);
            let at = item.column.min(last);
            if let Some(col) = page.geometry.cols.get(at) {
                assert!(item.anchor == "float" || item.y + item.height <= col.bottom + 0.5);
            }
        }
    }
}

#[test]
fn layout_section_breaks_start_new_page_and_restart_numbering() {
    let mut s1 = section_basic("s1", 0);
    s1.header.odd = Some("S1H { $page }".to_string());
    s1.footer.odd = Some("S1F { $page } of { $total }".to_string());
    let mut s2 = section_basic("s2", 4);
    s2.restart_numbering = true;
    s2.start_number = 1;
    s2.first_page_different = true;
    s2.header.first = Some("FIRST".to_string());
    s2.header.odd = Some("S2H { $page }".to_string());
    s2.footer.odd = Some("S2F".to_string());
    let sections = vec![s1, s2];
    let lines = fixed_lines(8, "q");
    let fields = fixture_fields();
    let result = paginate_fixture(&lines, Some(&sections), Some(&fields));
    assert_eq!(result.total_pages, 2);
    assert_eq!(result.section_count, 2);
    assert_eq!(result.pages[1].section_id, "s2");
    assert!(result.pages[1].is_section_first);
    assert_eq!(result.pages[1].number, 1);
    assert_eq!(result.pages[0].footer_lines[0], "S1F 1 of 2");
}

#[test]
fn layout_footnote_references_stay_on_carrying_page() {
    let mut lines = fixed_lines(70, "p");
    lines[40] = Line {
        id: "fn".to_string(),
        kind: "footnote".to_string(),
        para_id: Some("fn".to_string()),
        text: "note".to_string(),
        footnote: Some(Footnote { id: "fn1".to_string(), text: "note".to_string() }),
        ..Line::default()
    };
    let fields = fixture_fields();
    let result = paginate_fixture(&lines, None, Some(&fields));
    let mut notes = Vec::new();
    for page in &result.pages {
        notes.extend(page.footnotes.iter().cloned());
    }
    assert_eq!(notes.len(), 1);
    let carrier = result.pages.iter().find(|page| page.lines.iter().any(|line| line.id == "fn"));
    if let Some(page) = carrier {
        assert_eq!(notes[0].page, page.index);
    } else {
        assert!(false, "footnote carrier page missing");
    }
}

#[test]
fn layout_identical_input_repaginates_deterministically() {
    let lines = fixed_lines(70, "p");
    let fields = fixture_fields();
    let a = paginate_fixture(&lines, None, Some(&fields));
    let b = paginate_fixture(&lines, None, Some(&fields));
    let sig_a: Vec<&str> = a.pages.iter().map(|p| p.signature.as_str()).collect();
    let sig_b: Vec<&str> = b.pages.iter().map(|p| p.signature.as_str()).collect();
    assert_eq!(sig_a.join("|"), sig_b.join("|"));
    assert_eq!(a.keep_firings, b.keep_firings);
    assert_eq!(a.pages[0].signature, page_signature(&a.pages[0]));
}

#[test]
fn layout_repaginate_reuses_unchanged_page_prefix() {
    let lines = fixed_lines(70, "p");
    let fields = fixture_fields();
    let prev = paginate_fixture(&lines, None, Some(&fields));
    let mut edited = fixed_lines(70, "p");
    edited[66].text = "Edited on last page".to_string();
    let next_fields = Fields {
        title: "Title".to_string(),
        author: String::new(),
        date: String::new(),
    };
    let next = repaginate(Some(&prev), &edited, None, None, Some(&next_fields));
    assert_eq!(next.reused_count, 2);
    assert_eq!(next.changed_from, 2);
    assert_eq!(next.pages[0], prev.pages[0]);
    assert_eq!(next.pages[1], prev.pages[1]);
    assert_eq!(next.changed_pages, vec![2]);
}

#[test]
fn layout_empty_and_missing_inputs_are_safe() {
    let empty = paginate_input(&[], None, None, None, None);
    assert_eq!(empty.total_pages, 1);
    let fields = fixture_fields();
    let blank = paginate_fixture(&[], None, Some(&fields));
    assert!(blank.pages[0].lines.is_empty());
    assert_eq!(used(None), 0.0);
    assert_eq!(capacity(None), 0.0);
    assert!(fits(None, 0.0));
    assert_eq!(resolve_fields(None, &json!({})), "");
    assert!(footnote_of(None).is_none());
}

#[test]
fn layout_page_variant_resolves_first_even_odd() {
    assert_eq!(page_variant_for(&page_for_chrome(2, false), false), "even");
    assert_eq!(page_variant_for(&page_for_chrome(3, false), false), "odd");
    assert_eq!(page_variant_for(&page_for_chrome(1, true), true), "first");
    assert_eq!(page_variant_for(&page_for_chrome(2, true), false), "even");
}

#[test]
fn layout_variant_value_falls_back_first_to_odd_to_default() {
    let both = Variants { odd: Some("O".to_string()), even: Some("E".to_string()), first: None };
    assert_eq!(variant_value(Some(&both), "first", None), "O");
    let odd_only = Variants { odd: Some("O".to_string()), even: None, first: None };
    assert_eq!(variant_value(Some(&odd_only), "even", None), "O");
    let default = Variants { odd: Some("D".to_string()), even: None, first: None };
    assert_eq!(variant_value(None, "odd", Some(&default)), "D");
    assert_eq!(variant_value(Some(&Variants::default()), "odd", None), "");
}

#[test]
fn layout_resolve_fields_substitutes_supported_tokens() {
    let ctx = json!({
        "page": 3, "total": 9, "title": "Ti", "author": "Au", "date": "Da"
    });
    let out = resolve_fields(
        Some("P{$page}/{$total} { $title } { $author } { $date } { $nope }"),
        &ctx,
    );
    assert_eq!(out, "P3/9 Ti Au Da { $nope }");
    assert_eq!(resolve_fields(None, &json!({})), "");
    require_text(&suite("docs/modules/79_layout_headers.js"), "NS.FIELD_RE =", "field regex exported");
}

#[test]
fn layout_resolve_page_chrome_resolves_headers_footers_watermark() {
    let section = Section {
        id: "s".to_string(),
        name: String::new(),
        start_line: 0,
        restart_numbering: false,
        start_number: 1,
        first_page_different: true,
        header: Variants {
            first: Some("FH { $page }".to_string()),
            odd: Some("OH { $page }".to_string()),
            even: Some("EH { $page }".to_string()),
        },
        footer: Variants {
            first: Some("FF".to_string()),
            odd: Some("OF { $page } of { $total }".to_string()),
            even: Some("EF".to_string()),
        },
        watermark: Some("WM { $title }".to_string()),
        geometry: GeometryOverrides::default(),
    };
    let fields = Fields { title: "T".to_string(), author: "A".to_string(), date: "D".to_string() };
    let mut page = page_for_chrome(2, true);
    resolve_page_chrome(&mut page, &section, &fields, 8);
    assert_eq!(page.variant, "first");
    assert_eq!(page.header_lines[0], "FH 2");
    assert_eq!(page.footer_lines[0], "FF");
    assert_eq!(page.watermark, "WM T");
    let mut odd = page_for_chrome(3, false);
    resolve_page_chrome(&mut odd, &section, &fields, 8);
    assert_eq!(odd.header_lines[0], "OH 3");
    assert_eq!(odd.footer_lines[0], "OF 3 of 8");
}

#[test]
fn layout_static_pagination_computes_totals_and_reuses_signatures() {
    let source = suite("docs/modules/78_layout_paginate.js");
    let chrome = find_index(
        &source,
        "NS.resolvePageChrome(item, sections[item.sectionIndex], fields, pages.length)",
        "chrome wiring",
    );
    let signature = find_index(&source, "item.signature = NS.pageSignature(item)", "signature wiring");
    let reuse = find_index(
        &source,
        "prior[reused].signature === fresh.pages[reused].signature",
        "prefix reuse wiring",
    );
    assert!(chrome < signature && signature < reuse);
}

#[test]
fn layout_static_header_footer_chrome_is_computed_not_counter() {
    let source = suite("docs/modules/79_layout_headers.js");
    require_text(&source, "total: total", "chrome receives computed total");
    require_text(&source, "page.variant = variant", "chrome stores resolved variant");
    assert!(count_matches(&source, "NS.resolveFields(") >= 3);
}
