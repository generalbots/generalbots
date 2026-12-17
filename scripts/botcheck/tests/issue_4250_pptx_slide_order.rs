//! Offline Rust botcheck regression for #4250.
//!
//! Presentation order must come from a namespace-aware read of the complete
//! `p:sldIdLst` manifest, never from literal tag/attribute scanners. A legal
//! whitespace, quote or namespace-alias variant must resolve the same persistent
//! IDs and parts, and import/edit/save must keep addressing slides by that
//! stable identity. Partial or invalid manifests fail with the bad reference
//! instead of silently becoming a shorter writable deck.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn has(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "{label}: expected `{needle}` in shipped source"
    );
}

fn lacks(source: &str, needle: &str, label: &str) {
    assert!(
        !source.contains(needle),
        "{label}: unexpected `{needle}` in shipped source"
    );
}

#[test]
fn slide_order_reads_the_manifest_with_namespace_aware_xml() {
    let order = read("botserver/crates/botslides/src/pptx/order.rs");
    let xml = read("botserver/crates/botslides/src/ooxml/xml.rs");

    has(&order, "Document::parse(&presentation)", "presentation XML is parsed");
    has(
        &order,
        "document.root_in_ns(\"presentation\", PRESENTATION_NS)",
        "presentation root is resolved by namespace",
    );
    has(
        &order,
        "resolve_part_target(\"ppt/presentation.xml\", &rel.target)",
        "slide targets resolve relative to the presentation part",
    );
    has(
        &order,
        "validate_slide_part(archive, &part, relationship_id)?",
        "every resolved slide part is validated before acceptance",
    );
    has(
        &order,
        "duplicate presentation relationship Id {id}",
        "duplicate relationship IDs identify the bad ID",
    );
    has(
        &order,
        "duplicate persistent slide id {persistent}",
        "duplicate persistent slide IDs are rejected",
    );
    has(
        &order,
        "references missing presentation relationship {relationship_id}",
        "a missing relationship names the unresolved r:id",
    );
    has(
        &order,
        "targets missing part {part}",
        "a missing slide part names the unresolved package part",
    );
    has(&order, "has type '{}', not slide", "non-slide relationship types fail");
    has(&order, "presentation slide relationship {relationship_id} is external", "external slide relationships fail");
    has(
        &order,
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide",
        "transitional slide relationship type is validated",
    );
    has(
        &order,
        "http://purl.oclc.org/ooxml/officeDocument/relationships/slide",
        "strict slide relationship type is validated",
    );

    // Legal XML whitespace/quote/alias variants cannot drop an entry through a
    // literal scanner.
    lacks(&order, "find(\"<p:sldId \")", "no literal slide-id tag scanner");
    lacks(&order, "find(\"<Relationship \")", "no literal Relationship scanner");
    lacks(
        &order,
        "let needle = format!(\"{name}=\\\"\")",
        "no quote-specific attribute scanner",
    );
    lacks(
        &order,
        "trimmed.rsplit('/').next() == Some(\"slide\")",
        "relationship type is not accepted by suffix alone",
    );

    // A present list is authoritative even when empty; the filename fallback is
    // only for a package whose presentation manifest is absent.
    has(
        &order,
        "if entry_ids.is_empty() {\n        return Ok(Some(Vec::new()));\n    }",
        "an empty slide list preserves unreferenced slide parts instead of adding them",
    );
    has(
        &order,
        "let Some(presentation) = read_part(archive, \"ppt/presentation.xml\")? else {\n        return Ok(None);\n    };",
        "filename fallback only when presentation.xml is absent",
    );
    has(
        &order,
        "let Some(list_id) = find_slide_list(&document, presentation_id) else {\n        return Ok(None);\n    };",
        "filename fallback only when p:sldIdLst is absent",
    );
    lacks(&order, "if !found_entry", "no partial or empty list fallback");

    has(&xml, "resolve_prefix(&scope, &prefix)", "namespace prefixes are resolved");
    has(&xml, "skip_ws(xml, &mut cursor)", "XML whitespace is legal inside tags");
    has(&xml, "let quote = xml[cursor..].chars().next().filter(|c| *c == '\"' || *c == '\\'');", "single and double quotes are accepted");
    has(&xml, "pub(crate) fn attr_in_ns", "r:id is resolved in the relationships namespace");
    has(&xml, "pub(crate) fn resolve_part_target", "relationship targets resolve relative to their source part");

    let fixture = root()
        .join("bottest")
        .join("tests")
        .join("fixtures")
        .join("office-fidelity")
        .join("Rice_and_Beans_Nutrition.pptx");
    assert!(fixture.is_file(), "the 11-slide reference fixture must exist at {}", fixture.display());
}

#[test]
fn open_edit_save_tracks_persistent_slide_identity() {
    let import = read("botserver/crates/botslides/src/pptx/import.rs");
    let ooxml = read("botserver/crates/botslides/src/ooxml/mod.rs");
    let source = read("botserver/crates/botslides/src/pptx/source.rs");
    let model = read("botserver/crates/botslides/src/pptx/model.rs");
    let alignment = read("botserver/crates/botslides/src/pptx/alignment.rs");
    let preserve = read("botserver/crates/botslides/src/pptx/preserve.rs");
    let surgery_parts = read("botserver/crates/botslides/src/pptx/surgery_parts.rs");
    let master = read("botserver/crates/botslides/src/pptx/master.rs");

    has(
        &import,
        "let slide_order = crate::pptx::order::slide_order(bytes)?;",
        "import reads presentation order",
    );
    has(&import, "slide_ref.key(),", "imported slide ids are the persistent source keys");
    has(&import, "id: slide_id,", "the editor model carries the persistent source id");
    has(
        &ooxml,
        "let order = slide_order(bytes)?;",
        "preserving scan reads presentation order",
    );
    has(&ooxml, "source_id: slide_ref.key(),", "source scan carries persistent identity");
    has(&source, "pub source_id: String,", "source slide keeps persistent identity");
    has(&model, "pub source_id: Option<String>,", "model slide keeps persistent identity");
    has(&model, "source_id: Some(slide.id.clone()),", "model projects slide identity");
    has(&alignment, "let mut source_by_id: HashMap<&str, usize>", "alignment matches by persistent id first");
    has(&alignment, "if !claimed_ids.insert(id)", "duplicate identities are ambiguous, never guessed");
    has(&preserve, "let source_slide = &source.slides[*source_index];", "patches address the aligned source part");
    has(&preserve, "plan_slide(*model_index, source_slide, model_slide, &mut report)", "text edits are planned against the persistent slide");
    has(&surgery_parts, "Document::parse(presentation)", "slide add/delete reads the manifest namespace-aware");
    has(&surgery_parts, "attr_in_ns(element, \"id\", OFFICE_REL_NS)", "sldId relationship ids use namespace-aware attributes");
    has(&surgery_parts, "raw_element(presentation, element)", "surviving sldId tags are preserved verbatim");
    has(
        &master,
        "fn relationship_id_attr(&self) -> Option<&str>",
        "master-chain presentation order also handles namespace aliases for r:id",
    );

    // The old test only checked strings. The committed runtime regressions now
    // open the real fixture and a 28-slide deck through import, preserve_pptx,
    // cold reopen and second save under every legal manifest variant.
    let support = read("botserver/crates/botslides/tests/pptx_slide_order_support/mod.rs");
    let variants = read("botserver/crates/botslides/tests/pptx_slide_order.rs");
    let identity = read("botserver/crates/botslides/tests/pptx_slide_order_identity.rs");
    has(
        &variants,
        "bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx",
        "runtime regression opens the 11-slide fixture",
    );
    has(&variants, "FIXTURE_SHA256", "runtime regression pins the fixture identity");
    has(
        &variants,
        "fn every_manifest_variant_keeps_eleven_slides_and_only_the_edit_changes()",
        "runtime fixture test exercises every legal manifest variant",
    );
    has(
        &variants,
        "fn twenty_eight_slides_survive_every_variant_and_edit()",
        "runtime 28-slide variant coverage is committed",
    );
    has(&variants, "\"WHY THIS PLATE\"", "the fixture edit changes a known text token");
    has(&support, "load_pptx_preserving(variant)", "runtime test opens the variant package");
    has(&support, "load_pptx(variant)", "runtime test imports the variant package");
    has(&support, "PreservedPptx::Unchanged(bytes, report)", "no-edit save is exercised");
    has(&support, "PreservedPptx::Patched(bytes, report)", "open/edit/save is exercised");
    has(
        &support,
        "changed_parts(variant, &patched)",
        "the runtime test asserts only the intended slide part changes",
    );
    has(
        &support,
        "PreservedPptx::Unchanged(second, report)",
        "cold reopen and second save are exercised",
    );
    has(
        &support,
        "\"multiline_relationships\"",
        "multiline Relationship elements are a variant",
    );
    has(
        &identity,
        "fn hidden_notes_hyperlinks_sections_and_custom_shows_survive_persistent_edits()",
        "runtime identity scenario covers hidden flags, notes, hyperlinks, sections and custom shows",
    );
    has(&identity, "a:hlinkClick", "the runtime scenario retains a hyperlink");
    has(&identity, "show=\\\"0\\\"", "the runtime scenario retains a hidden slide");
    has(&identity, "<p14:sectionLst", "the runtime scenario retains sections");
    has(&identity, "<p:custShowLst>", "the runtime scenario retains custom-show membership");
}

#[test]
fn regression_checks_cover_partial_missing_and_negative_manifests() {
    let order = read("botserver/crates/botslides/src/pptx/order.rs");
    has(
        &order,
        "fn whitespace_quotes_and_namespace_aliases_keep_the_same_order()",
        "parser regression covers whitespace, quotes and namespace aliases",
    );
    has(
        &order,
        "fn a_partial_manifest_is_an_error_not_a_shorter_deck()",
        "partial resolution regression is separate from the missing-manifest fallback",
    );
    has(
        &order,
        "fn duplicate_relationship_ids_and_non_slide_targets_fail()",
        "negative regressions reject duplicate ids and non-slide targets",
    );
    has(
        &order,
        "fn a_package_without_a_slide_list_falls_back_to_the_file_names()",
        "fully missing manifest fallback remains covered",
    );
    let preserve_export = read("botserver/crates/botslides/src/pptx/preserve_export.rs");
    has(
        &preserve_export,
        "reason = Some(\"source_unreadable\");\n                // The source manifest could not be validated",
        "an unreadable manifest names its failure reason",
    );
    has(
        &preserve_export,
        "refused = true;",
        "an invalid manifest refuses authoritative write-back",
    );
    has(
        &preserve_export,
        "in_place: false,",
        "a regenerated recovery preview is never written in place over the source package",
    );

    let variants = read("botserver/crates/botslides/tests/pptx_slide_order.rs");
    let identity = read("botserver/crates/botslides/tests/pptx_slide_order_identity.rs");
    has(
        &variants,
        "fn partial_resolution_fails_while_a_missing_manifest_falls_back_to_file_names()",
        "runtime partial resolution is covered separately from a fully missing manifest",
    );
    has(
        &variants,
        "missing presentation relationship",
        "partial resolution names the bad relationship instead of shortening the deck",
    );
    has(
        &variants,
        "remove_part(&original, \"ppt/presentation.xml\")",
        "fully missing presentation manifest fallback is covered at runtime",
    );
    has(
        &identity,
        "fn negative_copies_name_the_bad_reference_and_refuse_authoritative_writeback()",
        "negative copies are exercised at runtime",
    );
    has(&identity, "missing_part", "a removed referenced slide part is a negative copy");
    has(
        &identity,
        "duplicate_relationship_id",
        "a duplicate relationship id is a negative copy",
    );
    has(&identity, "non_slide_target", "a non-slide target is a negative copy");
    has(&identity, "assert!(exported.refused", "a corrupt source sets refused");
    has(
        &identity,
        "Some(\"source_unreadable\")",
        "a corrupt source reports source_unreadable",
    );
    has(
        &identity,
        "!exported.in_place",
        "a recovery preview is never written in place",
    );
}
