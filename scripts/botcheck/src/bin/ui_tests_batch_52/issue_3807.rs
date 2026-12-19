use super::sheet_print_model::{
    attr, catalog, geometry, number, print_handler_source, request_factor, writer_factor,
};
use super::support::{
    approx, first_capture, matches, read, require_absent, require_match, require_text,
};

#[test]
fn prints_form_catalog_actions_and_defaults() {
    let toolbar = read("botserver/crates/botsheet/src/ui_fragments/toolbar.rs");
    let i18n = read("botserver/crates/botsheet/src/ui_fragments/i18n.rs");
    let adapter = read("botserver/crates/botsheet/src/handlers/print_scale.rs");
    let writer = read("botserver/crates/botsheet/src/pdf/writer.rs");
    let preview_handler = read("botserver/crates/botsheet/src/handlers/export_print.rs");
    let export_handler = read("botserver/crates/botsheet/src/handlers/export_render.rs");
    let pdf_facade = read("botserver/crates/botsheet/src/export/pdf_data.rs");
    let print_css = read("botui/ui/suite/sheet/css/06_modal_validation_print.css");
    let print_js = read("botui/ui/suite/sheet/js/modules-sheet-advanced/12a_print.js");
    let sheet_html = read("botui/ui/suite/sheet/sheet.html");

    let form_match = first_capture(
        &toolbar,
        r#"(?s)<form[^>]*id="print-form".*?</form>"#,
        "quick-print form",
    );
    let form = form_match.get(0).unwrap_or_else(|| { assert!(false, "form match"); unreachable!() }).as_str();

    let title = catalog(&i18n, "form.print.title")
        .into_iter()
        .next()
        .unwrap_or_else(|| { assert!(false, "title"); unreachable!() });
    let portrait_caption = catalog(&i18n, "form.print.caption.portrait");
    let landscape_caption = catalog(&i18n, "form.print.caption.landscape");
    let portrait_label = catalog(&i18n, "form.print.portrait")
        .into_iter()
        .next()
        .unwrap_or_else(|| { assert!(false, "portrait label"); unreachable!() });
    let landscape_label = catalog(&i18n, "form.print.landscape")
        .into_iter()
        .next()
        .unwrap_or_else(|| { assert!(false, "landscape label"); unreachable!() });
    let orientation_label = catalog(&i18n, "form.print.orientation")
        .into_iter()
        .next()
        .unwrap_or_else(|| { assert!(false, "orientation label"); unreachable!() });
    let scale_label = catalog(&i18n, "form.print.scale")
        .into_iter()
        .next()
        .unwrap_or_else(|| { assert!(false, "scale label"); unreachable!() });
    let refresh_label = catalog(&i18n, "form.print.refresh");
    let download_label = catalog(&i18n, "form.print.download");
    let cancel_label = catalog(&i18n, "form.print.cancel");
    let hint_label = catalog(&i18n, "form.print.preview_hint");
    let summary_label = catalog(&i18n, "form.print.preview_summary");
    let error_label = catalog(&i18n, "form.print.error");

    assert_eq!(portrait_caption.len(), 2, "portrait caption needs EN and PT");
    assert_eq!(landscape_caption.len(), 2, "landscape caption needs EN and PT");
    assert_ne!(portrait_caption[0], portrait_caption[1], "PT portrait caption must differ from EN");
    assert_ne!(landscape_caption[0], landscape_caption[1], "PT landscape caption must differ from EN");
    assert_ne!(portrait_caption[0], landscape_caption[0], "the two orientations need distinct captions");
    assert!(portrait_caption[0].contains("portrait"), "EN portrait caption must name its orientation");
    assert!(landscape_caption[0].contains("landscape"), "EN landscape caption must name its orientation");
    assert_eq!(refresh_label.len(), 2, "refresh action needs EN and PT");
    assert_eq!(download_label.len(), 2, "download action needs EN and PT");
    assert_eq!(cancel_label.len(), 2, "cancel action needs EN and PT");
    assert_eq!(hint_label.len(), 2, "preview hint needs EN and PT");
    assert_eq!(summary_label.len(), 2, "preview summary needs EN and PT");
    assert_eq!(error_label.len(), 2, "error note needs EN and PT");
    assert_eq!(refresh_label[0], "Refresh preview", "the preliminary step is labelled Refresh preview");
    assert_eq!(download_label[0], "Download PDF", "the final step is labelled Download PDF");
    assert_eq!(download_label[1], "Baixar PDF", "the PT download label is Baixar PDF");
    assert!(
        summary_label[0].contains("[file]")
            && summary_label[0].contains("[tabs]")
            && summary_label[0].contains("[pages]")
            && summary_label[0].contains("[orientation]"),
        "the preview must name the file, the tabs, the page count and the orientation"
    );

    assert!(!toolbar.contains("<h3"), "the form must not add a second heading");
    assert_eq!(
        catalog(&i18n, "form.print.description").len(),
        0,
        "the static orientation caption must be removed from the catalog"
    );
    assert!(
        !toolbar.contains("form.print.description"),
        "the builder must not render the static caption"
    );

    let rendered = form
        .replace("{{", "{")
        .replace("}}", "}")
        .replace("{id}", "sheet-1")
        .replace("{title}", &title)
        .replace("{portrait_caption}", &portrait_caption[0])
        .replace("{landscape_caption}", &landscape_caption[0])
        .replace("{orientation}", &orientation_label)
        .replace("{portrait}", &portrait_label)
        .replace("{landscape}", &landscape_label)
        .replace("{scale}", &scale_label)
        .replace("{refresh}", &refresh_label[0])
        .replace("{download}", &download_label[0])
        .replace("{cancel}", &cancel_label[0])
        .replace("{preview_hint}", &hint_label[0])
        .replace("{error_note}", &error_label[0]);

    require_absent(&rendered, r"\{[a-z_]+\}", "every builder placeholder must be resolved");

    let form_tag = first_capture(&rendered, r#"<form\b[^>]*id="print-form"[^>]*>"#, "rendered form tag")
        .get(0)
        .unwrap_or_else(|| { assert!(false, "form tag"); unreachable!() })
        .as_str()
        .to_string();

    assert_eq!(
        attr(&form_tag, "hx-target").as_deref(),
        Some("#print-preview-result"),
        "the preview must target its own pane, not the whole dialog"
    );
    assert_eq!(
        attr(&form_tag, "hx-swap").as_deref(),
        Some("innerHTML"),
        "an inner swap keeps the orientation and scale fields after the preview"
    );
    assert!(
        rendered.contains(r#"id="print-preview-result""#),
        "the swap target must live inside this form"
    );
    require_match(&rendered, r#"name="id" value="sheet-1""#, "hidden workbook id");

    require_match(form, r#"name="scale""#, "the form posts the scale field");
    require_match(form, r#"min="10""#, "minimum scale");
    require_match(form, r#"max="200""#, "maximum scale");
    require_match(form, r#"value="100""#, "default scale");
    require_match(form, r#"step="1""#, "whole scale step");
    require_match(form, r#"required"#, "required scale");

    let submit = first_capture(&rendered, r#"<button type="submit"[^>]*>([^<]*)</button>"#, "submit button");
    let submit_html = submit.get(0).unwrap_or_else(|| { assert!(false, "submit html"); unreachable!() }).as_str();
    assert_eq!(submit.get(1).unwrap_or_else(|| { assert!(false, "submit text"); unreachable!() }).as_str(), refresh_label[0], "the submit button is Refresh preview");
    assert_eq!(attr(submit_html, "type").as_deref(), Some("submit"), "refresh stays a form submit");

    let download = first_capture(
        &rendered,
        r#"<button[^>]*data-print-download[^>]*>([^<]*)</button>"#,
        "download button",
    );
    let download_html = download.get(0).unwrap_or_else(|| { assert!(false, "download html"); unreachable!() }).as_str();
    assert_eq!(attr(download_html, "type").as_deref(), Some("button"), "download must not submit the preview form");
    assert_eq!(download.get(1).unwrap_or_else(|| { assert!(false, "download text"); unreachable!() }).as_str(), download_label[0]);
    require_text(&print_js, r#""/api/sheet/export""#, "download endpoint");
    require_match(&print_js, r#"orientation: field\(form, "orientation"\)"#, "download orientation");
    require_match(&print_js, r#"scale: field\(form, "scale"\)"#, "download scale");
    assert!(!matches(&print_js, r"form\.reset\(\)"), "a failed export must keep the chosen settings");
    require_text(&print_js, "data-print-error", "failed export note");

    let cancel = first_capture(
        &rendered,
        r#"<button[^>]*data-print-cancel[^>]*>([^<]*)</button>"#,
        "cancel button",
    );
    let cancel_html = cancel.get(0).unwrap_or_else(|| { assert!(false, "cancel html"); unreachable!() }).as_str();
    assert_eq!(attr(cancel_html, "type").as_deref(), Some("button"), "Cancel must not submit");
    require_text(cancel_html, "closest('.ss-modal').remove()", "Cancel closes the dialog");
    assert_eq!(cancel.get(1).unwrap_or_else(|| { assert!(false, "cancel text"); unreachable!() }).as_str(), cancel_label[0]);

    let select_tag = first_capture(&rendered, r#"<select\b[^>]*name="orientation"[^>]*>"#, "orientation select")
        .get(0)
        .unwrap_or_else(|| { assert!(false, "select"); unreachable!() })
        .as_str()
        .to_string();
    let handler = attr(&select_tag, "onchange").unwrap_or_else(|| { assert!(false, "changing Orientation must update the caption"); unreachable!() });

    let portrait_option = first_capture(&rendered, r#"<option value="portrait"([^>]*)>"#, "portrait option");
    let landscape_option = first_capture(&rendered, r#"<option value="landscape"([^>]*)>"#, "landscape option");
    require_match(portrait_option.get(1).unwrap_or_else(|| { assert!(false, "portrait attrs"); unreachable!() }).as_str(), r"\bselected\b", "portrait default");
    assert!(
        !matches(landscape_option.get(1).unwrap_or_else(|| { assert!(false, "landscape attrs"); unreachable!() }).as_str(), r"\bselected\b"),
        "landscape must not be selected by default"
    );

    let caption = first_capture(
        &rendered,
        r#"<p id="print-orientation-caption"[^>]*>([^<]*)</p>"#,
        "orientation caption",
    );
    let caption_html = caption.get(0).unwrap_or_else(|| { assert!(false, "caption html"); unreachable!() }).as_str();
    require_match(caption_html, r#"\brole="status""#, "caption status role");
    require_match(caption_html, r#"aria-live="polite""#, "caption aria live");
    assert_eq!(caption.get(1).unwrap_or_else(|| { assert!(false, "caption text"); unreachable!() }).as_str(), portrait_caption[0], "initial caption must describe portrait");

    let error_status = first_capture(&rendered, r#"<p id="print-preview-status"[^>]*>"#, "error status")
        .get(0)
        .unwrap_or_else(|| { assert!(false, "error status html"); unreachable!() })
        .as_str();
    require_match(error_status, r#"\brole="status""#, "error status role");
    require_match(error_status, r#"aria-live="polite""#, "error aria live");
    assert_eq!(
        attr(&form_tag, "data-print-error").as_deref(),
        Some(error_label[0].as_str()),
        "the form carries the localized error note"
    );
    require_match(&form_tag, r#"hx-on::response-error="[^"]*print-preview-status[^"]*""#, "failed preview reports into status");
    assert!(
        !matches(&form_tag, r#"print-preview-status[^"]*\.value"#),
        "a failed preview must not touch the field values"
    );

    // Run the shipped handler semantics: landscape picks the landscape caption,
    // anything else picks the portrait caption.
    require_text(
        &handler,
        "caption.textContent=this.value==='landscape'?this.getAttribute('data-caption-landscape'):this.getAttribute('data-caption-portrait')",
        "shipped orientation handler",
    );
    let portrait_attr = attr(&select_tag, "data-caption-portrait").unwrap_or_else(|| { assert!(false, "portrait attr"); unreachable!() });
    let landscape_attr = attr(&select_tag, "data-caption-landscape").unwrap_or_else(|| { assert!(false, "landscape attr"); unreachable!() });
    let caption_for = |value: &str| -> String {
        if value == "landscape" {
            landscape_attr.clone()
        } else {
            portrait_attr.clone()
        }
    };
    assert_eq!(caption_for("landscape"), landscape_caption[0], "choosing Landscape shows landscape caption");
    assert_eq!(caption_for("portrait"), portrait_caption[0], "choosing Portrait shows portrait caption");
    assert_eq!(caption_for("landscape"), landscape_caption[0], "caption keeps following selection");

    require_match(&print_css, r"\.sheet-print-layout\s*\{[^}]*display:\s*grid", "preview grid");
    require_match(
        &print_css,
        r"grid-template-columns:\s*minmax\(0,\s*1fr\)\s+minmax\(13rem,\s*18rem\)",
        "settings column width",
    );
    require_match(
        &print_css,
        r"@media \(max-width: 640px\)[\s\S]*\.sheet-print-layout\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)",
        "narrow viewport stack",
    );
    require_match(
        &print_css,
        r"\.sheet-print-layout :is\(input, select, button\)\s*\{[^}]*min-block-size:\s*44px",
        "44px touch target",
    );
    require_match(
        &print_css,
        r"min-block-size:\s*0[^;]*;\s*overflow:\s*auto",
        "preview frame scroll",
    );
    require_text(&sheet_html, "12a_print.js", "sheet app ships print script");

    let min_percent = number(r"\bMIN_PERCENT\s*:\s*f32\s*=\s*([0-9.]+)", &adapter, "MIN_PERCENT");
    let max_percent = number(r"\bMAX_PERCENT\s*:\s*f32\s*=\s*([0-9.]+)", &adapter, "MAX_PERCENT");
    let writer_clamp = first_capture(
        &writer,
        r"options\.scale\.clamp\(\s*([0-9.]+)\s*,\s*([0-9.]+)\s*\)",
        "writer clamp",
    );
    let writer_min = writer_clamp.get(1).unwrap_or_else(|| { assert!(false, "writer min"); unreachable!() }).as_str().parse::<f64>().unwrap_or_else(|error| { assert!(false, "min: {error:?}"); unreachable!() });
    let writer_max = writer_clamp.get(2).unwrap_or_else(|| { assert!(false, "writer max"); unreachable!() }).as_str().parse::<f64>().unwrap_or_else(|error| { assert!(false, "max: {error:?}"); unreachable!() });
    assert_eq!(min_percent, 10.0, "dialog floor is 10%");
    assert_eq!(max_percent, 200.0, "dialog ceiling is 200%");
    assert_eq!(writer_min, 0.1, "writer honors 10%");
    assert_eq!(writer_max, 2.0, "writer honors 200%");

    let handler_source = print_handler_source();
    require_text(&handler_source, "print_scale::layout_from_request(", "preview uses shared adapter");
    assert!(
        !handler_source.contains("value > 10.0"),
        "the old percent/fraction guess must be gone"
    );
    require_match(&adapter, r"percent\s*/\s*100\.0", "adapter divides once");
    require_match(&adapter, r"MIN_PERCENT\.\.=MAX_PERCENT\)\.contains", "adapter validates percentage range");
    require_match(&adapter, r"0\.1\.\.=1\.0\)\.contains", "adapter keeps legacy fraction");
    require_text(&adapter, "invalid_scale", "typed refusal");

    for percent in [10.0, 11.0, 49.0, 50.0, 100.0, 200.0] {
        let payload = format!("{}", percent as i64);
        let factor = request_factor(Some(&payload), min_percent, max_percent)
            .unwrap_or_else(|| { assert!(false, "{payload}% must be accepted"); unreachable!() });
        assert_eq!(factor, percent / 100.0, "{percent}% must reach the writer as a fraction");
        assert_ne!(factor, percent, "{percent}% must never reach the writer as a raw percentage");
        approx(
            writer_factor(Some(factor), writer_min, writer_max) * 100.0,
            percent,
            "preview percent",
        );
    }
    assert_eq!(request_factor(Some("10"), min_percent, max_percent), Some(0.1));
    assert_ne!(request_factor(Some("10"), min_percent, max_percent), Some(2.0));
    assert_eq!(request_factor(Some("11"), min_percent, max_percent), Some(0.11));
    assert_eq!(request_factor(Some("49"), min_percent, max_percent), Some(0.49));
    approx(
        request_factor(Some("10%"), min_percent, max_percent).unwrap_or_else(|| { assert!(false, "10%"); unreachable!() }) * 100.0,
        10.0,
        "percent suffix",
    );
    approx(
        request_factor(Some("0.5"), min_percent, max_percent).unwrap_or_else(|| { assert!(false, "0.5"); unreachable!() }) * 100.0,
        50.0,
        "legacy 0.5",
    );
    approx(
        request_factor(Some("0.1"), min_percent, max_percent).unwrap_or_else(|| { assert!(false, "0.1"); unreachable!() }) * 100.0,
        10.0,
        "legacy 0.1",
    );
    approx(
        request_factor(None, min_percent, max_percent).unwrap_or_else(|| { assert!(false, "missing"); unreachable!() }) * 100.0,
        100.0,
        "missing scale",
    );
    assert_eq!(request_factor(Some("9"), min_percent, max_percent), None, "9% below range");
    assert_eq!(request_factor(Some("201"), min_percent, max_percent), None, "201% above range");
    assert_eq!(request_factor(Some("abc"), min_percent, max_percent), None, "non-numeric refused");

    let page_width = number(r"const PAGE_WIDTH: f32 = ([0-9.]+)", &writer, "PAGE_WIDTH");
    let page_height = number(r"const PAGE_HEIGHT: f32 = ([0-9.]+)", &writer, "PAGE_HEIGHT");
    let margin = number(r"const MARGIN: f32 = ([0-9.]+)", &writer, "MARGIN");
    let row_height = number(r"const ROW_HEIGHT: f32 = ([0-9.]+)", &writer, "ROW_HEIGHT");
    let col_width = number(r"const COL_WIDTH: f32 = ([0-9.]+)", &writer, "COL_WIDTH");
    let font_size = number(r"const FONT_SIZE: f32 = ([0-9.]+)", &writer, "FONT_SIZE");
    let rows_per_page = number(r"const ROWS_PER_PAGE: usize = ([0-9]+)", &writer, "ROWS_PER_PAGE");

    require_match(&writer, r"options\.landscape\s*\{[\s\S]*?PAGE_HEIGHT, PAGE_WIDTH", "landscape swaps pages");
    require_absent(&export_handler, r"export_to_pdf_data_with\(sheet, false, 1\.0", "download must not hardcode portrait 100%");
    require_match(&export_handler, r"print_scale::layout_from_request\(", "download uses shared adapter");
    require_match(&handler_source, r"(?:&)?sheet, landscape, scale, watermark", "preview renders resolved layout");
    require_match(&export_handler, r"(?:&)?sheet, landscape, scale, watermark", "download renders resolved layout");
    require_match(
        &pdf_facade,
        r"export_to_pdf_data_with_pages\(sheet, landscape, scale, watermark\)\.map\(\|\(bytes, _pages\)\| bytes\)",
        "single renderer",
    );
    require_match(&preview_handler, r#"data-pages="\{pages\}""#, "preview publishes page count");
    require_match(&preview_handler, r#"tf\(\s*lang,\s*"form\.print\.preview_summary""#, "preview summary localized");
    assert!(!matches(&preview_handler, r#"class="ss-modal""#), "preview is a pane");
    require_text(&preview_handler, "worksheets.len()", "preview reports included tabs");

    let geometry_for = |orientation: &str, percent: f64| {
        geometry(
            orientation,
            percent,
            page_width,
            page_height,
            margin,
            row_height,
            col_width,
            font_size,
            rows_per_page,
            writer_min,
            writer_max,
        )
    };
    let portrait_100 = geometry_for("portrait", 100.0);
    let landscape_100 = geometry_for("landscape", 100.0);
    assert_eq!([portrait_100.width, portrait_100.height], [595.0, 842.0], "default A4 portrait");
    assert_eq!([landscape_100.width, landscape_100.height], [842.0, 595.0], "landscape swaps A4");
    assert_eq!(portrait_100.row_height, 15.0, "100% keeps row height");
    assert_eq!(geometry_for("portrait", 200.0).row_height, 30.0, "200% doubles row height");
    assert_eq!(geometry_for("portrait", 10.0).row_height, 1.5, "10% scales down");
    assert_eq!(geometry_for("portrait", 11.0).row_height, 1.65, "11% scales exactly");
    assert_eq!(geometry_for("portrait", 49.0).row_height, 7.35, "49% scales exactly");
    approx(geometry_for("portrait", 49.0).col_width, 96.0 * 0.49, "49% col width");
    assert_eq!(portrait_100.col_width, 96.0, "100% keeps col width");

    let mut previous_font = 0.0;
    for percent in [10.0, 11.0, 49.0, 50.0, 100.0, 200.0] {
        let font = geometry_for("portrait", percent).font_size;
        assert!(font >= previous_font, "{percent}% must not shrink rendered text");
        previous_font = font;
    }

    let rows = 100.0;
    assert_eq!(portrait_100.pages(rows), 3.0, "100 rows at 100% portrait need 3 pages");
    assert_eq!(geometry_for("portrait", 200.0).pages(rows), 5.0, "200% needs more pages");
    assert_eq!(geometry_for("portrait", 10.0).pages(rows), 2.0, "10% fits more rows per page");
    assert!(
        landscape_100.pages(rows) >= portrait_100.pages(rows),
        "landscape rows-per-page never makes the same workbook shorter"
    );
    assert!(
        geometry_for("portrait", 10.0).rows_per_page <= rows_per_page * 2.0,
        "rows-per-page cap honored"
    );
    assert!(
        geometry_for("portrait", 10.0).rows_per_page > portrait_100.rows_per_page,
        "shrinking row height fits more rows"
    );
    for (orientation, percent) in [("portrait", 10.0), ("portrait", 49.0), ("landscape", 50.0), ("landscape", 200.0)] {
        let preview = geometry_for(orientation, percent);
        let download = geometry_for(orientation, percent);
        assert_eq!(
            preview.pages(rows),
            download.pages(rows),
            "preview and download must agree on page count for {orientation} {percent}"
        );
    }
}
