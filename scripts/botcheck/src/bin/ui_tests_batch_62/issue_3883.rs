use super::bulk_model::{BulkWorld, Provider, SlideSpec};
use super::support::{require_text, suite};
use std::collections::BTreeSet;

#[test]
fn slides_bulk_labels_3883() {
    let shared = suite("slides/modules/20_outline_shared.js");
    require_text(
        &shared,
        "function soInterpolate(text, params)",
        "outline translation interpolation helper exists",
    );
    require_text(
        &shared,
        "value = value.split(\"{$\" + name + \"}\").join(String(params[name]));",
        "Fluent token form is interpolated",
    );
    let bulk = suite("slides/modules/24_bulk_ops.js");
    require_text(
        &bulk,
        "function rowEntries()",
        "row list builder exists",
    );
    require_text(
        &bulk,
        "if (raw.indexOf(\"local-\") === 0) return;",
        "local preview clones are skipped",
    );
    require_text(
        &bulk,
        "setAttribute(\"data-bulk-key\", entry.key)",
        "rows carry their stable thumb key",
    );
    let a11y = suite("slides/modules/26_accessibility.js");
    require_text(
        &a11y,
        "slides-outline-a11y-summary",
        "accessibility summary key exists",
    );
    require_text(
        &a11y,
        "slides-outline-a11y-status",
        "accessibility status key exists",
    );

    // No translation provider: two slides are named Slide 1 / Slide 2.
    let mut world = BulkWorld::with_deck(
        Provider::None,
        &[SlideSpec::index("0"), SlideSpec::index("1")],
    );
    world.bulk_open();
    assert_eq!(
        world.labels(),
        vec!["Slide 1".to_string(), "Slide 2".to_string()],
        "fallback labels interpolate the number"
    );
    assert_eq!(
        world.checkbox_names(),
        vec!["Slide 1".to_string(), "Slide 2".to_string()],
        "checkbox names match the rows"
    );
    assert!(
        world.labels().iter().all(|text| !text.contains('{')),
        "no raw token leaks"
    );

    // A catalog without the key still interpolates the fallback.
    let mut world = BulkWorld::with_deck(
        Provider::catalog(&[]),
        &[
            SlideSpec::index("0").with_key("a").with_title("Agenda"),
            SlideSpec::index("1").with_key("b").with_title("Metrics"),
            SlideSpec::index("2").with_key("c").with_title("Team"),
        ],
    );
    world.bulk_open();
    assert_eq!(
        world.labels(),
        vec![
            "Slide 1 — Agenda".to_string(),
            "Slide 2 — Metrics".to_string(),
            "Slide 3 — Team".to_string(),
        ],
        "number plus title"
    );
    assert_eq!(
        world.checkbox_names(),
        world.labels(),
        "distinct accessible names"
    );
    let unique = world
        .checkbox_names()
        .into_iter()
        .collect::<BTreeSet<_>>();
    assert_eq!(unique.len(), 3, "three unique names");

    // Duplicate previews list once and the row targets its own thumb.
    let mut world = BulkWorld::with_deck(
        Provider::catalog(&[]),
        &[
            SlideSpec::index("0").with_key("alpha").with_title("Alpha"),
            SlideSpec::index("0").with_key("beta").with_title("Beta"),
            SlideSpec::index("local-dup-1")
                .local()
                .with_title("Alpha copy"),
        ],
    );
    world.bulk_open();
    assert_eq!(
        world.rows.len(),
        2,
        "one row per deck slide, clone skipped"
    );
    assert_eq!(
        world.labels(),
        vec![
            "Slide 1 — Alpha".to_string(),
            "Slide 1 — Beta".to_string()
        ],
        "distinct labels"
    );
    world.stub_confirm(true);
    assert!(
        world.check_label("Slide 1 — Beta"),
        "the Beta row is ambiguous or missing"
    );
    world.press("slides-outline-bulk-delete");
    assert_eq!(
        world.confirm_detail.clone().unwrap_or_default(),
        vec!["Slide 1 — Beta".to_string()],
        "confirmation names the selected slide"
    );
    assert!(
        world.thumb_attached(0),
        "Alpha is untouched"
    );
    assert!(
        !world.thumb_attached(1),
        "Beta is the slide that left"
    );
    assert_eq!(
        world.labels(),
        vec!["Slide 1 — Alpha".to_string()],
        "list follows the removal"
    );

    // The confirmation detail carries no raw token.
    let mut world = BulkWorld::with_deck(
        Provider::None,
        &[SlideSpec::index("0"), SlideSpec::index("1")],
    );
    world.bulk_open();
    world.stub_confirm(false);
    assert!(world.check_label("Slide 1"), "Slide 1 row missing");
    assert!(world.check_label("Slide 2"), "Slide 2 row missing");
    world.press("slides-outline-bulk-hide");
    let detail = world.confirm_detail.clone().unwrap_or_default();
    assert_eq!(
        detail,
        vec!["Slide 1".to_string(), "Slide 2".to_string()],
        "detail lists the selected slides"
    );
    assert!(
        detail.iter().all(|text| !text.contains('{')),
        "no {{n}} or {{title}}"
    );

    // Move keeps the label with the slide and the selection by key.
    let mut world = BulkWorld::with_deck(
        Provider::catalog(&[]),
        &[
            SlideSpec::index("0").with_key("a").with_title("A"),
            SlideSpec::index("1").with_key("b").with_title("B"),
            SlideSpec::index("2").with_key("c").with_title("C"),
        ],
    );
    world.bulk_open();
    assert!(
        world.check_label("Slide 2 — B"),
        "the B row is ambiguous or missing"
    );
    world.press("slides-outline-bulk-move-down");
    assert_eq!(world.order_keys(), "acb", "B moved below C");
    assert_eq!(
        world.thumb_titles(),
        vec!["A".to_string(), "B".to_string(), "C".to_string()],
        "each thumb keeps its own title"
    );
    assert_eq!(
        world.labels(),
        vec![
            "Slide 1 — A".to_string(),
            "Slide 3 — C".to_string(),
            "Slide 2 — B".to_string(),
        ],
        "labels follow the slides, not the positions"
    );
    assert_eq!(
        world.checked_keys(),
        vec!["b".to_string()],
        "the moved slide stays selected"
    );
    world.undo();
    assert_eq!(world.order_keys(), "abc", "undo restores the deck");

    // Zero slides shows the empty state, one slide shows a single row.
    let mut empty = BulkWorld::with_deck(Provider::None, &[]);
    empty.bulk_open();
    assert_eq!(empty.rows.len(), 0, "no rows for an empty deck");
    assert_eq!(
        empty.empty_note.as_deref(),
        Some("No slides loaded"),
        "empty state text"
    );
    let mut single = BulkWorld::with_deck(
        Provider::None,
        &[SlideSpec::index("0").with_key("only").with_title("Solo")],
    );
    single.bulk_open();
    assert_eq!(
        single.labels(),
        vec!["Slide 1 — Solo".to_string()],
        "one row for one slide"
    );

    // A delayed locale refresh relabels the open panel and keeps the selection.
    let spanish = Provider::catalog(&[
        ("slides-outline-untitled", "Diapositiva {n}"),
        ("slides-outline-titled", "Diapositiva {n} — {title}"),
        (
            "slides-outline-a11y-summary",
            "{n} elemento(s) necesitan texto alternativo",
        ),
    ]);
    let mut world = BulkWorld::with_deck(
        Provider::catalog(&[]),
        &[
            SlideSpec::index("0").with_key("a").with_title("A"),
            SlideSpec::index("1").with_key("b").with_title("B"),
        ],
    );
    world.bulk_open();
    assert!(
        world.check_label("Slide 2 — B"),
        "the B row is ambiguous or missing"
    );
    world.set_provider(spanish);
    world.emit_locale_changed();
    assert_eq!(
        world.labels(),
        vec![
            "Diapositiva 1 — A".to_string(),
            "Diapositiva 2 — B".to_string(),
        ],
        "refreshed labels"
    );
    assert_eq!(
        world.checked_keys(),
        vec!["b".to_string()],
        "selection survives the refresh"
    );

    // The accessibility summary interpolates its count.
    let mut world = BulkWorld::with_deck(
        Provider::catalog(&[]),
        &[SlideSpec::index("0")
            .with_key("a")
            .with_title("A")
            .with_image()],
    );
    world.a11y_open();
    let summary = world.a11y_summary.clone().unwrap_or_default();
    assert_eq!(
        summary, "1 item(s) need a text alternative",
        "count in the summary"
    );
    assert_eq!(
        world.status, "1 item(s) need review",
        "count in the status"
    );
    assert!(!summary.contains('{'), "no raw token in the summary");
    assert!(!world.status.contains('{'), "no raw token in the status");
}
