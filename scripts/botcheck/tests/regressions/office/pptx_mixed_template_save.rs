//! Regression coverage for #4263. A saved mixed-template PPTX
//! keeps each slide's layout → master → theme chain, local overrides and the
//! unreferenced master design intact. These checks inspect the shipped source
//! and never launch a browser, server or runtime.

use std::fs;
use std::path::PathBuf;

fn source(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn has(text: &str, needle: &str, reason: &str) {
    assert!(text.contains(needle), "{reason}: expected `{needle}`");
}

fn lacks(text: &str, needle: &str, reason: &str) {
    assert!(!text.contains(needle), "{reason}: found `{needle}`");
}

#[test]
fn master_chain_resolves_layouts_and_themes_by_part_not_display_name() {
    let master = source("botserver/crates/botslides/src/pptx/master.rs");
    has(
        &master,
        "fn layout_master_part(&self, layout_part: &str) -> Option<String>",
        "layout → master resolution is keyed by the part name",
    );
    has(
        &master,
        "self.related_part_by_kind(layout_part, \"slideMaster\")",
        "the layout relationship is followed first",
    );
    has(
        &master,
        "resolve_target(master.as_str(), &rel.target)",
        "missing layout relationships fall back to the master's own part linkage",
    );
    has(
        &master,
        "let master_part = layout_part\n            .as_deref()\n            .and_then(|part| self.layout_master_part(part));",
        "resolve_slide uses the chain-aware master lookup",
    );
    has(
        &master,
        "fn theme_colors_for_resolved(",
        "a slide resolves its own master theme palette",
    );
    has(
        &master,
        "masters.insert(part, master);",
        "masters are keyed and kept by part, not by display name",
    );
    has(
        &master,
        "layouts.insert(part, layout);",
        "layouts are keyed and kept by part, not deduplicated by display name",
    );
    has(
        &master,
        "self.layouts.values().map(|layout| self.layout_summary(layout)).collect()",
        "every layout part is summarised independently",
    );
}

#[test]
fn import_resolves_each_slide_with_its_own_master_theme() {
    let paint = source("botserver/crates/botslides/src/pptx/paint.rs");
    has(
        &paint,
        "pub(super) fn from_source_theme(",
        "the palette builder accepts one master theme and colour map",
    );
    has(
        &paint,
        "let slot = map.resolve_slot(alias);",
        "colour-map aliases resolve inside that master's palette",
    );

    let import = source("botserver/crates/botslides/src/pptx/import.rs");
    has(
        &import,
        "let resolved_theme = master_chain\n        .zip(resolved.as_ref())\n        .and_then(|(chain, resolved)| chain.theme_colors_for_resolved(resolved));",
        "import uses the slide's resolved chain theme instead of a deck-wide theme1",
    );
    has(
        &import,
        "let theme = resolved_theme.as_ref().unwrap_or(fallback_theme);",
        "packages without an inheritance chain keep the theme fallback",
    );
    has(
        &import,
        "first_run_scheme_color(sp_xml, theme)",
        "a locally overridden scheme colour run keeps its explicit colour",
    );
    has(
        &import,
        "fn first_run_scheme_color(",
        "local scheme colour overrides are resolved through the slide theme",
    );
}

#[test]
fn preserve_keeps_inheritance_and_uses_the_neighbouring_layout_for_new_slides() {
    let preserve = [
        source("botserver/crates/botslides/src/pptx/preserve.rs"),
        source("botserver/crates/botslides/src/pptx/preserve_helpers.rs"),
    ]
    .join("\n");
    has(
        &preserve,
        "if authored.bold.is_none() && shape.format.bold == imported.format.bold {",
        "inherited weight is normalised away instead of serialised into the slide",
    );
    has(
        &preserve,
        "if authored.color.is_none() && shape.format.color == imported.format.color {",
        "an inherited/fallback colour is not hard-coded by a text edit",
    );
    has(
        &preserve,
        "if source_shape.geometry.is_none() && shape.rotation == imported.rotation {",
        "a missing transform keeps inheriting rotation from the layout/master chain",
    );
    has(
        &preserve,
        "find_map(|slot| layout_from_slot(slot))",
        "a new slide follows its nearest surviving neighbour's layout",
    );
    has(
        &preserve,
        ".find_map(|slide| inherited_layout(original, &slide.part))",
        "a new slide falls back to a real layout only after checking its neighbours",
    );
    has(
        &preserve,
        "(0..*index)\n                    .rev()\n                    .find_map(|slot| layout_from_slot(slot))",
        "the nearest surviving predecessor's layout wins on mixed-template decks",
    );
    lacks(
        &preserve,
        "let layout = source\n        .slides\n        .iter()\n        .find_map(|slide| inherited_layout(original, &slide.part));",
        "new slides no longer all copy the first slide's layout",
    );
}

#[test]
fn mixed_template_behavioral_regressions_are_wired() {
    let modules = source("botserver/crates/botslides/src/pptx/mod.rs");
    has(&modules, "mod mixed_template_fixture;", "synthetic mixed-template fixture is wired");
    has(&modules, "mod mixed_template_parts;", "fixture XML builders are wired");
    has(&modules, "mod mixed_template_tests;", "mixed inheritance tests are wired");
    has(&modules, "mod mixed_template_save_tests;", "mixed save tests are wired");

    let fixture = source("botserver/crates/botslides/src/pptx/mixed_template_fixture.rs");
    has(&fixture, "pub(super) fn mixed_template_deck(", "KEY02-like deck builder exists");
    has(&fixture, "let slide_count = if single_slide { 1 } else { 3 };", "single-slide seed and A/B/A deck are both generated");
    has(&fixture, "for layout in 1..=13usize", "all thirteen layout parts are generated");
    has(&fixture, "if layout != 7", "layout 7 exercises the master-side layout relationship fallback");
    has(&fixture, "logoA.png", "master A has its own inherited logo");
    has(&fixture, "backgroundB.png", "master B has its own background image");

    let parts = source("botserver/crates/botslides/src/pptx/mixed_template_parts.rs");
    has(&parts, "showMasterSp=\\\"0\\\"", "one slide suppresses master graphics");
    has(&parts, "overrideClrMapping", "one slide carries a color-map override");
    has(&parts, "a:schemeClr val=\"accent1\"", "a local run override uses the slide's own theme");
    has(&parts, "typeface=\"+mj-lt\"", "layout title fonts inherit from each master theme");

    let tests = source("botserver/crates/botslides/src/pptx/mixed_template_tests.rs");
    has(&tests, "fn master_chain_resolves_ab_slides_themes_and_all_thirteen_layouts", "mixed master/layout chain test exists");
    has(&tests, "assert_eq!(masters.len(), 2", "both masters are asserted");
    has(&tests, "assert_eq!(layouts.len(), 13", "all 13 layouts are asserted");
    has(&tests, "theme_colors_for_resolved", "per-slide master palettes are asserted");
    has(&tests, "showMasterSp=0 suppresses master graphics", "hidden master graphics are asserted");
    has(&tests, "fn single_slide_seed_noop_and_derived_title_edit_keep_every_non_slide_part", "single-slide seed no-op/edit test exists");
    has(&tests, "Derived title", "the single-slide seed carries a derived title");
    has(&tests, "PreservedPptx::Unchanged", "no-op save returns original bytes");
    has(&tests, "raw_entry(edited, &name)", "all non-slide parts are compared raw");

    let save_tests = source("botserver/crates/botslides/src/pptx/mixed_template_save_tests.rs");
    has(&save_tests, "fn editing_only_the_b_title_keeps_inheritance_overrides_and_logo_counts", "B-title edit regression exists");
    has(&save_tests, "fn reorder_and_added_slide_keep_the_mixed_chain_and_spare_layouts", "reorder/added-slide regression exists");
    has(&save_tests, "no inherited fill is serialized", "no fallback-driven color drift is asserted");
    has(&save_tests, "no slide-level logo copy", "no new slide-level artwork copies are asserted");
    has(&save_tests, "slideLayout7.xml", "a slide added next to B follows B's layout");

    let manifest = source("botsampledocs/manifest.json");
    has(&manifest, "\"NEG-PPTX-LAYOUT-REDIRECT\"", "the same-named layout redirect negative control is pinned");
    let redirect = source("scripts/botcheck/tests/regressions/office/pptx_layout_redirect.rs");
    has(
        &redirect,
        "same_named_layout_redirect_fails_threshold_one_with_identical_slide_text",
        "the layout redirect control fails threshold 1 with identical slide XML",
    );
}

#[test]
fn package_surgery_keeps_every_non_slide_relationship_intact() {
    let surgery = source("botserver/crates/botslides/src/pptx/surgery.rs");
    has(
        &surgery,
        ".filter(|entry| !entry.is_slide || !removed_rids.contains(&entry.id))",
        "reorder/add/delete keep master, theme and other non-slide relationships",
    );
    has(
        &surgery,
        "rewrite_package_editing(original, &edits)?",
        "untouched parts stay raw-copied",
    );
    let preserve = source("botserver/crates/botslides/src/pptx/preserve.rs");
    has(
        &preserve,
        "let patched = update_pptx_parts_and_structure(original, &patches, &structures)?;",
        "text edits patch only the named slide parts",
    );
    has(
        &preserve,
        "PreservedPptx::Unchanged(original.to_vec(), report)",
        "a no-op save returns the source bytes untouched",
    );
}
