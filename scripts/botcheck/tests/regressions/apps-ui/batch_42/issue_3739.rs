use super::support::OrAssert;
use super::docs_match::{DocMatch, Options};
use super::docs_model::{Dialog, DocsWorld};

const FIXTURE: &str =
    "<table><tbody><tr><td><p>cat</p></td></tr></tbody></table><p>c<strong>at</strong></p>";

fn dialog(find: &str, replace: &str) -> Dialog {
    Dialog::new(find, replace, Options::default())
}

fn find_matches(world: &DocsWorld, article: usize, query: &str) -> Vec<DocMatch> {
    world
        .dom
        .find_matches(article, query, &Options::default())
}

fn node_key(world: &DocsWorld, matches: &[DocMatch]) -> Vec<String> {
    matches
        .iter()
        .map(|item| {
            item.segments
                .iter()
                .map(|s| format!("{}:{}:{}", s.node, s.start, s.end))
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect()
}

fn nodes_with_tag(world: &DocsWorld, article: usize, tag: &str) -> Vec<usize> {
    world
        .dom
        .descendants(article)
        .into_iter()
        .filter(|id| world.dom.nodes[*id].tag.as_deref() == Some(tag))
        .collect()
}

#[test]
fn fixture_previews_exactly_two_distinct_ranges() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", FIXTURE);
    let matches = find_matches(&world, article, "cat");
    assert_eq!(matches.len(), 2, "expected exactly two matches");
    assert!(matches.iter().all(|m| m.text == "cat"));
    assert!(
        matches.iter().any(|m| m.segments.len() == 2),
        "split paragraph maps to two text nodes"
    );
    let keys = node_key(&world, &matches);
    assert_ne!(keys[0], keys[1], "matches use different source ranges");

    let mut d = dialog("cat", "");
    assert_eq!(world.search(&mut d, Some(article)).len(), 2);
    assert_eq!(d.preview.len(), 2, "dialog renders two preview rows");
    assert_eq!(d.result_html.matches("gb-fr-preview-row").count(), 2);
}

#[test]
fn matches_in_different_blocks_render_distinguishable_preview_rows() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", FIXTURE);
    let mut d = dialog("cat", "tiger");
    let matches = world.search(&mut d, Some(article));
    assert_eq!(matches.len(), 2);
    assert_eq!(d.preview.len(), matches.len(), "one row per match");
    assert_ne!(
        d.preview[0].location, d.preview[1].location,
        "rows name different logical locations"
    );
    assert!(
        d.preview.iter().any(|row| row.location.contains("Table 1")),
        "table match names its table path: {:?}",
        d.preview.iter().map(|r| &r.location).collect::<Vec<_>>()
    );
    assert!(
        d.preview.iter().any(|row| row.location.contains("Paragraph")),
        "body match names its paragraph"
    );
    assert!(d.preview.iter().all(|row| row.change == "cat → tiger"));
}

#[test]
fn replace_all_writes_tiger_once_per_logical_paragraph() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", FIXTURE);
    let count = world.replace_all(&dialog("cat", "tiger"), Some(article));
    let cells = nodes_with_tag(&world, article, "td");
    let paragraphs = nodes_with_tag(&world, article, "p");
    assert_eq!(count, 2, "Replace All reports two replacements");
    assert_eq!(cells.len(), 1);
    assert_eq!(world.dom.text_content(cells[0]), "tiger", "cell reads exactly tiger");
    assert_eq!(paragraphs.len(), 2);
    for paragraph in &paragraphs {
        assert_eq!(world.dom.text_content(*paragraph), "tiger");
    }
    assert_eq!(world.dom.text_content(article), "tigertiger");
    let html = world.dom.inner_html(article);
    assert!(!html.contains("tigerer"), "no tigerer may exist: {html}");
    assert!(
        html.contains("tiger<strong></strong>") || html.contains("<strong></strong>"),
        "split formatting node preserved: {html}"
    );
    assert_eq!(world.status, "Replaced 2 occurrences");
    assert_eq!(world.saves.len(), 1);
    assert_eq!(world.saves[0].doc_id, "doc-3739");
}

#[test]
fn match_never_crosses_two_paragraphs_inside_a_cell() {
    let mut world = DocsWorld::new();
    let article = world.add_article(
        "doc-3739",
        "<table><tbody><tr><td><p>ca</p><p>t</p></td></tr></tbody></table>",
    );
    assert_eq!(find_matches(&world, article, "cat").len(), 0);
    let before = world.dom.inner_html(article);
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 0);
    assert_eq!(world.dom.inner_html(article), before);
}

#[test]
fn match_never_crosses_direct_cell_text_and_nested_paragraph() {
    let mut world = DocsWorld::new();
    let article = world.add_article(
        "doc-3739",
        "<table><tbody><tr><td>ca<p>t</p></td></tr></tbody></table>",
    );
    assert_eq!(find_matches(&world, article, "cat").len(), 0);
    let before = world.dom.inner_html(article);
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 0);
    assert_eq!(world.dom.inner_html(article), before);
}

#[test]
fn protected_widget_breaks_text_run() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<p>c<img src=\"x\" alt=\"\">at</p>");
    assert_eq!(find_matches(&world, article, "cat").len(), 0);
    let before = world.dom.inner_html(article);
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 0);
    assert_eq!(world.dom.inner_html(article), before);
}

#[test]
fn adjacent_occurrences_stay_separate() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<p>catcat</p>");
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 2);
    assert_eq!(world.dom.text_content(article), "tigertiger");
}

#[test]
fn shorter_replacement_keeps_other_occurrences_intact() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<p>cat cat</p>");
    assert_eq!(world.replace_all(&dialog("cat", "x"), Some(article)), 2);
    assert_eq!(world.dom.text_content(article), "x x");
}

#[test]
fn longer_replacement_inside_formatted_runs_does_not_duplicate() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<p>c<strong>at</strong>s</p>");
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 1);
    assert_eq!(world.dom.text_content(article), "tigers");
    assert!(!world.dom.inner_html(article).contains("tigerer"));
}

#[test]
fn two_formatted_words_in_one_paragraph_both_replace() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<p>c<strong>at</strong> c<em>at</em></p>");
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 2);
    assert_eq!(world.dom.text_content(article), "tiger tiger");
}

#[test]
fn list_inside_table_cell_replaces_each_item_once() {
    let mut world = DocsWorld::new();
    let article = world.add_article(
        "doc-3739",
        "<table><tbody><tr><td><ul><li>cat</li><li>cat</li></ul></td></tr></tbody></table>",
    );
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 2);
    let items = nodes_with_tag(&world, article, "li");
    assert_eq!(items.len(), 2);
    for item in items {
        assert_eq!(world.dom.text_content(item), "tiger");
    }
}

#[test]
fn blockquote_with_formatted_text_replaces_correctly() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<blockquote><p>c<em>at</em></p></blockquote>");
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 1);
    assert_eq!(world.dom.text_content(article), "tiger");
}

#[test]
fn styling_around_match_is_preserved() {
    let mut world = DocsWorld::new();
    let article = world.add_article(
        "doc-3739",
        "<p><em>cat</em> and <strong>cat</strong></p>",
    );
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 2);
    assert_eq!(
        world.dom.inner_html(article),
        "<p><em>tiger</em> and <strong>tiger</strong></p>"
    );
}

#[test]
fn regex_groups_replace_whole_match_literally() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<p>cat</p>");
    let options = Options {
        regex: true,
        ..Options::default()
    };
    let count = world.replace_all(&Dialog::new("(c)(at)", "$2$1", options), Some(article));
    assert_eq!(count, 1);
    assert_eq!(world.dom.text_content(article), "$2$1");
    assert!(!world.dom.inner_html(article).contains("cat"));
}

#[test]
fn zero_length_pattern_terminates_without_duplicating_text() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", "<p>cat</p>");
    let options = Options {
        regex: true,
        ..Options::default()
    };
    let count = world.replace_all(&Dialog::new("x*", "-", options), Some(article));
    assert!(count > 0 && count < 20, "zero-length matches terminate, got {count}");
    assert!(
        !world.dom.text_content(article).contains("cat"),
        "original text is not left duplicated: {}",
        world.dom.text_content(article)
    );
}

#[test]
fn text_in_separate_cells_replaced_once_per_cell() {
    let mut world = DocsWorld::new();
    let article = world.add_article(
        "doc-3739",
        "<table><tbody><tr><td>cat</td><td>cat</td></tr></tbody></table>",
    );
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 2);
    let cells = nodes_with_tag(&world, article, "td");
    assert_eq!(cells.len(), 2);
    for cell in cells {
        assert_eq!(world.dom.text_content(cell), "tiger");
    }
}

#[test]
fn direct_cell_text_and_nested_paragraph_each_replace_once() {
    let mut world = DocsWorld::new();
    let article = world.add_article(
        "doc-3739",
        "<table><tbody><tr><td>cat<p>cat</p></td></tr></tbody></table>",
    );
    assert_eq!(find_matches(&world, article, "cat").len(), 2);
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 2);
    let cells = nodes_with_tag(&world, article, "td");
    assert_eq!(world.dom.text_content(cells[0]), "tigertiger");
    assert!(!world.dom.inner_html(article).contains("tigerer"));
}

#[test]
fn nested_list_items_each_replace_once() {
    let mut world = DocsWorld::new();
    let article = world.add_article(
        "doc-3739",
        "<ul><li>cat<ul><li>cat</li></ul></li></ul>",
    );
    assert_eq!(find_matches(&world, article, "cat").len(), 2);
    assert_eq!(world.replace_all(&dialog("cat", "tiger"), Some(article)), 2);
    assert_eq!(world.dom.text_content(article), "tigertiger");
}

#[test]
fn one_undo_restores_exact_pre_replace_markup() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", FIXTURE);
    let before = world.dom.inner_html(article);
    world.replace_all(&dialog("cat", "tiger"), Some(article));
    assert_ne!(world.dom.inner_html(article), before);
    assert!(world.undo_replace(), "one undo is available");
    assert_eq!(world.dom.inner_html(article), before);
    assert!(!world.undo_replace(), "there is exactly one undo step");
}

#[test]
fn save_reopen_round_trip_keeps_replaced_text() {
    let mut world = DocsWorld::new();
    let article = world.add_article("doc-3739", FIXTURE);
    world.replace_all(&dialog("cat", "tiger"), Some(article));
    let saved = world.saves.last().cloned().or_assert("save recorded");
    assert_eq!(saved.doc_id, "doc-3739");
    let mut reopened = DocsWorld::new();
    let reopened_article = reopened.add_article("doc-3739", "<p>placeholder</p>");
    reopened.dom.set_inner_html(reopened_article, &saved.html);
    assert_eq!(reopened.dom.text_content(reopened_article), "tigertiger");
    assert!(!reopened.dom.inner_html(reopened_article).contains("tigerer"));
}
