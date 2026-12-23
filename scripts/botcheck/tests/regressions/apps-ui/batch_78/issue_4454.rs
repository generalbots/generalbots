use super::support::{block_at, declaration, ftl_value, parse_ftl, read, suite, Checks, LOCALES};

#[test]
fn mapping_rows_stack_readably_on_narrow_surfaces() -> Result<(), String> {
    let mut checks = Checks::new();
    let base_css = suite("migration/migration.css")?;
    let app = block_at(&base_css, ".gb-migration {")?;
    checks.same(
        declaration(app, "container-type")?,
        "inline-size".to_string(),
        "migration app is an inline-size container",
    );
    checks.same(
        declaration(app, "container-name")?,
        "gb-migration".to_string(),
        "migration container has a stable name",
    );

    let css = suite("migration/migration-console.css")?;
    let desktop = block_at(&css, ".gb-mig-map-row,\n.gb-mig-unmatched-row {")?;
    checks.same(
        declaration(desktop, "height")?,
        "40px".to_string(),
        "desktop mapping rows keep their 40 px contract",
    );
    checks.contains(
        &css,
        "grid-template-columns: 24px minmax(0, 1.4fr) 24px minmax(0, 1.4fr) 116px;",
        "desktop mapping grid",
    );
    checks.contains(
        &css,
        "grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);",
        "desktop unmatched grid",
    );
    checks.matches(
        &css,
        r"@container gb-migration \(max-width: 860px\)[\s\S]*\.gb-mig-map-row,\s*\.gb-mig-unmatched-row\s*\{[\s\S]*?height:\s*auto;",
        "narrow mapping rows follow their content height",
    );
    checks.matches(
        &css,
        r#"@container gb-migration \(max-width: 860px\)[\s\S]*\.gb-mig-map-row\s*\{[\s\S]*?grid-template-areas:\s*"check source status"\s*"check arrow arrow"\s*"check target-value target-value"\s*"check target target";"#,
        "narrow row keeps checkbox, source, direction, target and status together",
    );
    checks.matches(
        &css,
        r#"@container gb-migration \(max-width: 860px\)[\s\S]*\.gb-mig-unmatched-row\s*\{[\s\S]*?grid-template-areas:\s*"source"\s*"target-value"\s*"target";"#,
        "narrow unmatched row keeps both identities reachable",
    );
    checks.matches(
        &css,
        r"\.gb-mig-map-row\s+\.gb-mig-name,[\s\S]*?\.gb-mig-sub\s*\{[\s\S]*?overflow:\s*visible;[\s\S]*?text-overflow:\s*clip;[\s\S]*?white-space:\s*normal;[\s\S]*?overflow-wrap:\s*anywhere;",
        "narrow identities wrap without ellipsis",
    );
    checks.matches(
        &css,
        r"\.gb-mig-map-row select,\s*\.gb-mig-unmatched-row select\s*\{[\s\S]*?min-height:\s*44px;",
        "narrow mapping controls keep a usable touch target",
    );
    checks.contains(
        &css,
        ".gb-mig-map-target-value { display: none; }",
        "desktop hides the readable target mirror",
    );
    checks.matches(
        &css,
        r"@container gb-migration \(max-width: 860px\)[\s\S]*\.gb-mig-map-target-value\s*\{[\s\S]*?display:\s*block;[\s\S]*?overflow-wrap:\s*anywhere;",
        "narrow target mirror displays the full destination",
    );
    checks.contains(
        &css,
        ".gb-mig-row[data-unresolved=\"true\"] { box-shadow: inset 3px 0 0 var(--id-warn); }",
        "unresolved state remains visible",
    );
    checks.contains(
        &css,
        ".gb-mig-row select[data-state=\"duplicate\"] { border-color: var(--id-danger); }",
        "duplicate state remains visible",
    );

    let html = suite("migration/migration.html")?;
    checks.matches(
        &html,
        r#"(?s)^\s*<meta\s+name="viewport"\s+content="width=device-width, initial-scale=1\.0"\s*/?>[\s\S]*?<link\s+rel="stylesheet"\s+href="/suite/css/identity-tokens\.css"[\s\S]*?<link\s+rel="stylesheet"\s+href="/suite/migration/migration\.css""#,
        "standalone mobile route carries a viewport meta, tokens and reflows instead of 980 px desktop",
    );
    checks.matches(
        &html,
        r#"data-unmatched-queue tabindex="0" role="region"\s+aria-label="Unmatched queue" data-i18n-aria-label="migration-unmatched-title""#,
        "unmatched queue is a named keyboard scroller",
    );
    checks.matches(
        &html,
        r#"data-identity-table tabindex="0" role="region"\s+aria-label="Identity map" data-i18n-aria-label="migration-identity-title""#,
        "identity map is a named keyboard scroller",
    );
    let virtual_script = html
        .find("modules/03a_virtual_list.js")
        .ok_or_else(|| "migration.html is missing the virtual list module".to_string())?;
    let inventory_script = html
        .find("modules/03_inventory.js")
        .ok_or_else(|| "migration.html is missing the inventory module".to_string())?;
    let mapping_script = html
        .find("modules/04_mapping.js")
        .ok_or_else(|| "migration.html is missing the mapping module".to_string())?;
    checks.ok(
        virtual_script < inventory_script && inventory_script < mapping_script,
        "virtual list loads before inventory and mapping",
    );
    checks.finish("4454_layout")
}

#[test]
fn mapping_virtualizer_measures_offsets_and_restores_stable_rows() -> Result<(), String> {
    let mut checks = Checks::new();
    let virtual_source = suite("migration/modules/03a_virtual_list.js")?;
    checks.contains(&virtual_source, "measureRows", "virtual list supports measured rows");
    checks.contains(
        &virtual_source,
        "getBoundingClientRect",
        "row heights come from the rendered row",
    );
    checks.contains(
        &virtual_source,
        "recomputeOffsets",
        "offsets are recomputed after measurement",
    );
    checks.contains(
        &virtual_source,
        "ResizeObserver",
        "container resizes are observed",
    );
    checks.contains(
        &virtual_source,
        "window.addEventListener(\"resize\", handleResize)",
        "window resizes trigger relayout",
    );
    checks.contains(
        &virtual_source,
        "heights = Object.create(null)",
        "resize discards stale row measurements",
    );
    checks.contains(
        &virtual_source,
        "captureFocus",
        "repaints capture the focused row",
    );
    checks.contains(
        &virtual_source,
        "restoreFocus",
        "repaints restore focus by stable row id",
    );
    checks.contains(
        &virtual_source,
        "data-row-id",
        "rows expose stable ids",
    );
    checks.contains(
        &virtual_source,
        "data-focus-key",
        "controls expose stable focus keys",
    );
    checks.contains(
        &virtual_source,
        "offsets[start]",
        "rendered window uses recomputed offsets",
    );
    checks.rejects(
        &virtual_source,
        r"spacer\.style\.height\s*=\s*rows\.length\s*\*\s*rowHeight",
        "no fixed-height spacer remains",
    );

    let inventory = suite("migration/modules/03_inventory.js")?;
    checks.contains(
        &inventory,
        "return M.virtualList(container, options);",
        "inventory delegates to the shared virtual list",
    );

    let mapping = suite("migration/modules/04_mapping.js")?;
    checks.contains(
        &mapping,
        "var ROW_HEIGHT = 40;",
        "mapping keeps a 40 px initial estimate",
    );
    checks.same(
        mapping.matches("measureRows: true").count(),
        2,
        "mapping table and unmatched queue both measure rows",
    );
    checks.same(
        mapping.matches("rowKey: stableKey").count(),
        2,
        "mapping lists key rows by stable id",
    );
    checks.contains(
        &mapping,
        "var usedIds = Object.create(null);",
        "ingest tracks row id uniqueness",
    );
    checks.contains(
        &mapping,
        "id = id + \"#\" + suffix;",
        "duplicate input ids get a stable suffix",
    );
    checks.contains(
        &mapping,
        "node.setAttribute(\"data-row-id\", focusedId);",
        "identity rows carry their stable id",
    );
    checks.contains(
        &mapping,
        "check.setAttribute(\"data-focus-key\", \"toggle\");",
        "checkbox focus is keyed by control",
    );
    checks.contains(
        &mapping,
        "select.setAttribute(\"data-focus-key\", \"target\");",
        "target select focus is keyed by control",
    );
    checks.contains(
        &mapping,
        "state.mapping.selected[focusedId]",
        "checked state follows the stable row id",
    );
    checks.contains(
        &mapping,
        "node.setAttribute(\"data-row-id\", stableKey(row, index));",
        "unmatched rows carry their stable id",
    );
    checks.contains(
        &mapping,
        "tableHost._migPaint()",
        "mapping edits repaint measured rows after saving state",
    );
    checks.contains(
        &mapping,
        "gb-mig-map-target-value",
        "mapping rows render a readable full target",
    );
    checks.contains(
        &mapping,
        "function identityLabel(row)",
        "row controls derive a readable identity label",
    );
    checks.contains(
        &mapping,
        "return name + \" (\" + address + \")\";",
        "identity label includes the address when it differs from the name",
    );
    checks.same(
        mapping.matches("name: identityLabel(row)").count(),
        3,
        "checkbox and both target selects include the source address",
    );
    checks.finish("4454_virtualizer")
}

#[test]
fn mapping_preview_fixture_covers_long_duplicate_and_unmatched_rows() -> Result<(), String> {
    let mut checks = Checks::new();
    let preview = suite("migration/modules/00_preview.js")?;
    for needle in [
        "long.identity.with.shared.prefix.that.overflows.narrow.mapping.rows.",
        "id: \"u-201\"",
        "id: \"u-202\"",
        "name: \"Person Same Name\"",
        "id: \"u-203\"",
        "id: \"u-204\"",
        "match: \"duplicate\"",
        "shared.destination@target.example",
        "id: \"u-205\"",
        "action: \"unmatched\"",
    ] {
        checks.contains(&preview, needle, format!("preview fixture includes {needle}"));
    }
    checks.contains(
        &preview,
        "address: longA",
        "first long identity uses the shared-prefix address",
    );
    checks.contains(
        &preview,
        "address: longB",
        "second long identity differs only at the end of the address",
    );
    checks.contains(
        &preview,
        "{ address: longTargetA, name: \"Person Same Name\" }",
        "long destination targets stay selectable",
    );
    checks.contains(
        &preview,
        "{ address: longTargetB, name: \"Person Same Name\" }",
        "second long destination target stays selectable",
    );
    checks.contains(
        &preview,
        "{ address: duplicateTarget, name: \"Duplicate Target\" }",
        "duplicate destination target stays selectable",
    );
    checks.finish("4454_preview_fixture")
}

#[test]
fn mapping_scroller_names_use_existing_catalog_keys_in_every_locale() -> Result<(), String> {
    let mut checks = Checks::new();
    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/migration.ftl");
        let source = read(&relative)?;
        let entries = parse_ftl(&source)?;
        for key in ["migration-identity-title", "migration-unmatched-title"] {
            checks.ok(
                ftl_value(&entries, key).map_or(false, |value| !value.trim().is_empty()),
                format!("{locale} missing {key}"),
            );
        }
    }
    checks.finish("4454_catalogs")
}
