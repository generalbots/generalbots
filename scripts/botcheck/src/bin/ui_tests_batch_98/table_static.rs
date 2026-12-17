//! Static assertions from `webtest-docs-table/10_table.js` (#2482, #4205, #4206).

use super::support::{
    count_matches, find_index, forbid_text, require_text, slice_between, suite,
};

#[test]
fn table_static_commit_boundaries_and_model_ordering() {
    let commit = suite("docs/modules/33b_tables_commit.js");
    let body = slice_between(
        &commit,
        "function replaceTable",
        "NS.replaceTable = replaceTable",
        "replaceTable body",
    );
    require_text(body, "gbFormat(\"insertHTML\", html)", "native single-step write");
    require_text(body, "table.outerHTML = html", "fallback single-step write");
    assert_eq!(count_matches(body, "NS.save()"), 1);
    assert!(
        find_index(body, "NS.save()", "save call")
            > find_index(body, "table.outerHTML = html", "outerHTML write"),
        "save must follow the commit",
    );
    let rect_body = slice_between(
        &commit,
        "function selectionRect",
        "NS.selectionRect = selectionRect",
        "selectionRect body",
    );
    require_text(rect_body, "NS.layout(model)", "rectangle must be layout-driven");
    require_text(rect_body, "minR = Math.min", "rectangle tracks min row");
    require_text(rect_body, "maxC = Math.max", "rectangle tracks max column");

    let model_src = suite("docs/modules/33_tables_model.js");
    let model_body = slice_between(
        &model_src,
        "function modelToTable",
        "NS.modelToTable = modelToTable",
        "modelToTable body",
    );
    let apply_section = find_index(
        &model_body,
        "applyAttrs(section, model.sectionAttrs[tag])",
        "section attrs applied",
    );
    let apply_row = find_index(
        &model_body,
        "applyAttrs(tr, model.rowAttrs[r] || [])",
        "row attrs applied",
    );
    let append = find_index(&model_body, "table.appendChild(section)", "section appended");
    assert!(apply_section >= 0 && apply_row >= 0 && append > apply_row);
}

#[test]
fn table_static_toolbar_namespacing_placement_and_dialog_suspension() {
    let src = suite("docs/modules/35_tables_ui.js");
    let placement = suite("docs/modules/35c_tables_toolbar_placement.js");
    let css = suite("docs/docs-tables.css");
    for needle in [
        "createElementNS(SVG_NS, tag)",
        "svgNode(\"svg\")",
        "svgNode(\"path\")",
        "shape.setAttribute(\"d\", path)",
        "role\", \"toolbar",
        "role\", \"group",
        "id: \"danger\"",
        "gb-dtbl-danger",
        "setDisabled",
        "aria-pressed\", \"mixed\"",
        "data-i18n-title",
        "aria-label",
        "Escape",
        "restoreSelection",
        "UI.onToolbarKeyDown",
        "gb-dtbl-btn-label",
    ] {
        require_text(&src, needle, "table toolbar contract");
    }
    forbid_text(&src, "innerHTML = '<path", "svg/path must use createElementNS");
    for needle in [
        "toolbarRect.height",
        "getBoundingClientRect",
        "overlaps(box, cellRect)",
        "overlaps(box, headerRect)",
        "data-docs-tbl-placement",
        "safeBottom",
        "addEventListener(\"scroll\"",
        "visualViewport.addEventListener(\"resize\"",
        "visualViewport.addEventListener(\"scroll\"",
        "window.addEventListener(\"resize\"",
        "MutationObserver",
        "[aria-modal='true']",
    ] {
        require_text(&placement, needle, "toolbar placement contract");
    }
    require_text(&src, "hideToolbar", "toolbar hide helper");
    require_text(&src, "gb-dtbl-suspended", "toolbar suspension class");
    require_text(&css, "gb-dtbl-suspended", "css suspension rule");
    require_text(&css, "z-index: var(--z-popover", "popover layer token");
    require_text(&css, "pointer: coarse", "coarse pointer media query");
    require_text(&css, "44px", "touch target floor");
    let nav = suite("docs/modules/37_tables_nav.js");
    require_text(&nav, "optionsToolbar.contains(target)", "table nav yields to toolbar");
}

#[test]
fn table_static_design_presets_and_picker_contract() {
    let css = suite("docs/docs-tables.css");
    let authoring = suite("docs/modules/01a_authoring_css.js");
    let format = suite("docs/modules/34b_tables_format.js");
    let dialogs = suite("docs/modules/35b_tables_dialogs.js");
    for needle in [
        "docs-tbl-style-accent th",
        "background: var(--gb-accent",
        "color: var(--id-on-accent)",
        "docs-tbl-style-plain:not([data-docs-tbl-borders=\"1\"])",
        "outline: 1px dashed",
        "@media print",
        "docs-tbl-style-minimal",
        "docs-tbl-style-grid",
        "docs-tbl-style-banded",
        "docs-tbl-style-banded:not([data-docs-tbl-banded=\"0\"])",
    ] {
        require_text(&css, needle, "table design css contract");
    }
    require_text(
        &authoring,
        ":where(article.docs-doc-view) :where(table.docs-table)",
        "low specificity authoring baseline",
    );
    forbid_text(
        &authoring,
        "article.docs-doc-view table.docs-table th{background",
        "no high specificity authoring background rule",
    );
    for needle in [
        "stripInlineDesignProps(clone, \"full\")",
        "NS.setDesignState(clone, { style: key })",
        "stripInlineDesignProps(clone, \"border\")",
        "NS.setDesignState(clone, { borders: !design.borders })",
        "stripInlineDesignProps(clone, \"banded\")",
        "NS.setDesignState(clone, { banded: !design.banded })",
    ] {
        require_text(&format, needle, "format design op strips imported defaults");
    }
    for needle in [
        "gb-dtbl-style-thumb",
        "data-style\", key",
        "aria-pressed\", isCurrent",
        "aria-current\", \"true\"",
        "NS.setDesignState(target, { style: name })",
        "onClose: restore",
    ] {
        require_text(&dialogs, needle, "style picker contract");
    }
    let html = suite("docs/docs.html");
    let ui = find_index(&html, "35_tables_ui.js", "tables ui script");
    let place = find_index(&html, "35c_tables_toolbar_placement.js", "placement script");
    let dialog = find_index(&html, "35b_tables_dialogs.js", "dialogs script");
    assert!(ui < place && place < dialog);
}
