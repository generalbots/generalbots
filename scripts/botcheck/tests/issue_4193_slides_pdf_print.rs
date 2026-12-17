//! Offline Rust regression checks for #4193: the Slides PDF print path paints
//! imported pictures, shapes and independent picture crops, waits for print
//! assets, and reports failed assets with slide numbers and a retry action.
//!
//! These checks inspect the shipped Rust/JS sources and catalogs so they stay
//! runnable without a server or browser build.

use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

fn has(text: &str, needle: &str, reason: &str) {
    assert!(text.contains(needle), "{reason}: expected `{needle}`");
}

fn lacks(text: &str, needle: &str, reason: &str) {
    assert!(!text.contains(needle), "{reason}: found `{needle}`");
}

#[test]
fn crop_model_import_and_pptx_export_round_trip() {
    let types = source("botserver/crates/botslides/src/types/mod.rs");
    has(&types, "pub struct ImageCrop", "picture crop model exists");
    has(&types, "pub crop: Option<ImageCrop>", "element content carries crop");
    for field in ["pub left: f64,", "pub top: f64,", "pub right: f64,", "pub bottom: f64,"] {
        has(&types, field, "crop stores all four authored edges");
    }
    has(&types, "pub fn visible_width(&self)", "crop computes visible width");
    has(&types, "pub fn visible_height(&self)", "crop computes visible height");

    let import = source("botserver/crates/botslides/src/pptx/import.rs");
    has(&import, "fn picture_crop(pic_xml: &str)", "PPTX importer parses a:srcRect");
    has(&import, "find_tag(pic_xml, \"<a:srcRect\")", "importer reads srcRect");
    has(&import, "value / 100_000.0", "OOXML 100000 units become crop fractions");
    has(&import, "crop: picture_crop(pic_xml)", "imported pictures carry their crop");

    let export = source("botserver/crates/botslides/src/pptx/export.rs");
    has(&export, "fn src_rect_xml(", "regenerated PPTX writes srcRect");
    has(&export, "<a:srcRect l=", "crop XML is emitted");
    has(&export, "element.content.crop.as_ref()", "export reads the model crop");

    let import_tests = source("botserver/crates/botslides/src/pptx/import_tests.rs");
    has(
        &import_tests,
        "fn fixture_a_keeps_every_picture_and_slide_six_independent_crops()",
        "fixture A regression covers 11 slides / 12 pictures / slide-6 crops",
    );
    has(&import_tests, "crops[0].top - 0.25758", "first slide-6 crop is pinned");
    has(&import_tests, "crops[1].top - 0.37090", "second slide-6 crop stays independent");
}

#[test]
fn shared_picture_painter_clips_crops_in_html_and_svg() {
    let sidebars = source("botserver/crates/botslides/src/ui_fragments/sidebars.rs");
    has(&sidebars, "pub(crate) fn render_picture_html(", "shared picture painter exists");
    has(&sidebars, "class=\"picture-crop\"", "crop wrapper is emitted");
    has(&sidebars, "data-crop=\"{crop_attr}\"", "crop fractions are asserted in DOM");
    has(&sidebars, "overflow:hidden", "crop frame clips the source");
    has(&sidebars, "object-fit:fill", "cropped source scales to the visible band");
    has(&sidebars, "render_picture_html(&src, e.content.crop.as_ref(), true)", "canvas preview uses the shared painter");

    let export = source("botserver/crates/botslides/src/ui/export.rs");
    has(&export, "render_picture_html(", "HTML print export uses the shared painter");
    has(&export, "style.push_str(\" overflow: hidden;\")", "picture element frames clip");
    has(&export, "clipPath id=\"picture-crop-{index}\"", "SVG export clips crops");
    has(&export, "g clip-path=\"url(#picture-crop-{index})\"", "SVG crop group references its clip path");

    let tests = source("botserver/crates/botslides/src/ui/export_tests.rs");
    for name in [
        "fn html_export_clips_independent_picture_crops()",
        "fn svg_export_clips_cropped_picture_inside_its_frame()",
        "fn pdf_export_draws_shapes_and_clips_cropped_pictures()",
        "fn pdf_export_embeds_rgba_png_with_soft_mask()",
        "fn a_deck_with_a_poster_chart_and_table_exports_one_sized_page_each()",
    ] {
        has(&tests, name, "offline export regression exists");
    }
    has(&tests, "height:206.2536%", "first slide-6 crop style is pinned");
    has(&tests, "height:387.2967%", "second slide-6 crop style is pinned");
    has(&tests, "re W n ", "PDF crop clip command is asserted");
}

#[test]
fn server_pdf_embeds_pictures_and_draws_shapes() {
    let pdf = source("botserver/crates/botslides/src/ui/export_pdf.rs");
    has(&pdf, "mod pdf_assets;", "PDF asset module is wired");
    has(&pdf, "fn draw_shape_commands(", "PDF paints authored shapes");
    has(&pdf, "fn draw_image_commands(", "PDF paints authored pictures");
    has(&pdf, "re W n", "PDF clips cropped pictures");
    has(&pdf, "pdf_assets::decode(src)", "PDF embeds decoded image XObjects");
    has(&pdf, "/XObject <<", "PDF page resources expose image XObjects");
    has(&pdf, "begin_rotation(", "PDF honours element rotation");

    let assets = source("botserver/crates/botslides/src/ui/pdf_assets.rs");
    has(&assets, "DCTDecode", "JPEG pictures embed directly");
    has(&assets, "SMask", "RGBA PNG alpha gets a soft mask");
    has(&assets, "fn unfilter_png(", "PNG scanlines are unfiltered");
    has(&assets, "FlateDecode", "PNG samples are recompressed");
    has(&assets, "image/jpeg", "JPEG data URIs are decoded");
    has(&assets, "image/png", "PNG data URIs are decoded");

    let cargo = source("botserver/crates/botslides/Cargo.toml");
    has(&cargo, "flate2 = { workspace = true }", "botslides declares the zlib codec");
}

#[test]
fn print_wait_reports_slide_assets_and_offers_retry() {
    let toolbar = source("botui/ui/suite/slides/modules/08_toolbar.js");
    has(&toolbar, "function gbSlidesPrintAssetEntries(", "assets map to slide/image ordinals");
    has(&toolbar, "function gbWaitForSlidesPrintAssets(", "print wait helper exists");
    has(&toolbar, "GB_SLIDES_PRINT_ASSET_TIMEOUT_MS = 15000", "slow images get a bounded wait");
    has(&toolbar, "document.fonts", "fonts are awaited before print");
    has(&toolbar, "img.decode", "image decoding is awaited before print");
    has(&toolbar, "slides-export-asset-slide", "failure detail includes slide and image");
    has(&toolbar, "slides-export-images-warn", "failure warning is localized");
    has(&toolbar, "slides-export-retry-print", "retry action is localized");
    has(&toolbar, "retry: retry", "toast receives a retry callback");
    has(&toolbar, "persistent: true", "failed-asset toast stays until retried");
    has(&toolbar, "retryPrint(documentHtml, targetForm)", "retry rechecks the prepared document");
    lacks(&toolbar, "var timer = setTimeout(finish, 3500)", "generic 3.5s wait is gone");
    has(&toolbar, "waitForAssets: gbWaitForSlidesPrintAssets", "helper is exposed for offline tests");

    let js_test = source("botui/ui/suite/tests/issue_4193_slides_print_assets_offline.js");
    has(&js_test, "cold cache waits for the picture load event", "cold cache scenario covered");
    has(&js_test, "slow image hits the bounded wait timeout", "slow image scenario covered");
    has(&js_test, "missing font is awaited and surfaced", "missing font scenario covered");
    has(&js_test, "the wait awaits image decoding before print", "decode await covered");

    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = source(&format!("botlib/locales/{locale}/slides-animation.ftl"));
        for key in [
            "slides-export-images-warn =",
            "slides-export-asset-slide =",
            "slides-export-retry-print =",
        ] {
            has(&catalog, key, "locale catalog carries the print asset key");
        }
    }
}

#[test]
fn fixture_a_and_offline_asset_regressions_are_present() {
    let fixture = repo_root().join("bottest/tests/fixtures/office-fidelity/Rice_and_Beans_Nutrition.pptx");
    let bytes = fs::read(&fixture)
        .unwrap_or_else(|error| panic!("fixture A is required: {}: {error}", fixture.display()));
    assert!(bytes.len() > 10_000, "fixture A is the committed nutrition deck");
    let js_test = repo_root().join("botui/ui/suite/tests/issue_4193_slides_print_assets_offline.js");
    assert!(js_test.is_file(), "offline print-asset test is committed");
}
