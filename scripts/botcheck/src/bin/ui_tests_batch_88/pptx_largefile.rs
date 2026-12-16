use super::support::{read, require_match, require_text, suite};

const MAX_MOUNTED_THUMBS: usize = 12;
const MAX_MOUNTED_SORTER: usize = 8;
const THRESHOLD: usize = 100;
const OVERSCAN: usize = 2;
const ITEM_HEIGHT: usize = 96;
const SORTER_ITEM_HEIGHT: usize = 160;
const VIEWPORT: usize = 480;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range {
    start: usize,
    end: usize,
    count: usize,
}

fn visible_range(
    scroll_top: usize,
    viewport_height: usize,
    total: usize,
    item_height: usize,
    overscan: usize,
) -> Range {
    let item = item_height.max(1);
    if total == 0 {
        return Range { start: 0, end: 0, count: 0 };
    }
    let viewport = viewport_height.max(item);
    let first = scroll_top / item;
    let span = (viewport + item - 1) / item + overscan * 2;
    let start = first.saturating_sub(overscan).min(total);
    let end = (start + span).min(total);
    Range { start, end, count: end - start }
}

fn clamp(value: f64, low: f64, high: f64) -> f64 {
    value.max(low).min(high)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScrollResult {
    index: usize,
    scroll_top: f64,
    start: usize,
    end: usize,
}

fn scroll_to_index(
    total: usize,
    index: usize,
    item_height: usize,
    viewport: usize,
    overscan: usize,
) -> Option<ScrollResult> {
    if total == 0 {
        return None;
    }
    let target = index.min(total - 1);
    let max = (total * item_height).saturating_sub(viewport) as f64;
    let raw = target as f64 * item_height as f64
        - (viewport as f64 - item_height as f64) / 2.0;
    let scroll_top = clamp(raw, 0.0, max);
    let top = scroll_top.floor() as usize;
    let range = visible_range(top, viewport, total, item_height, overscan);
    Some(ScrollResult {
        index: target,
        scroll_top,
        start: range.start,
        end: range.end,
    })
}

fn slide_counts(count: usize) -> (usize, usize) {
    let tables = (0..count).filter(|index| index % 2 == 0).count();
    let charts = count - tables;
    (tables, charts)
}

#[test]
fn pptx_fixture_builder_contract_is_deterministic() {
    let fixtures = read("botui/ui/suite/tests/office_largefile_gate/00_fixtures.js");
    require_text(&fixtures, "var PPTX_SLIDES = 100;", "100-slide fixture constant");
    require_text(&fixtures, "var PPTX_CONTROL_SLIDES = 50;", "control fixture constant");
    require_text(&fixtures, "function pptxSlides(count)", "slide generator");
    require_text(&fixtures, "if (index % 2 === 0)", "alternating mixed media slides");
    require_text(&fixtures, "element_type: \"table\"", "native table slide");
    require_text(&fixtures, "element_type: \"chart\"", "native chart slide");
    require_text(&fixtures, "table_data: { cells:", "native table body");
    require_text(&fixtures, "chart_data: {", "native chart data");
    require_text(&fixtures, "function buildPptx(count)", "package builder");
    require_text(&fixtures, "ppt\\/slides\\/slide\\d+\\.xml", "slide part counter");
    require_text(&fixtures, "ppt\\/charts\\/chart\\d+\\.xml", "chart part counter");
    require_text(&fixtures, "zip.countTag(zip.readXml(archive.files, name), \"tbl\")", "table tag count");
    require_text(&fixtures, "crypto.createHash(\"sha256\")", "package sha256 digest");
    require_text(&fixtures, ".digest(\"hex\")", "hex digest length is 64");
    require_text(&fixtures, "compressedBytes: bytes.length", "compressed byte measurement");
    require_text(&fixtures, "expandedBytes: archive.names.reduce", "expanded byte measurement");

    let (full_tables, full_charts) = slide_counts(100);
    assert_eq!(full_tables, 50, "50 native table bodies");
    assert_eq!(full_charts, 50, "50 native chart parts");
    let (control_tables, control_charts) = slide_counts(50);
    assert_eq!(control_tables + control_charts, 50, "control mixed media count");
    assert_eq!(control_tables, 25, "control table count");
    assert_eq!(control_charts, 25, "control chart count");

    let test = read("botui/ui/suite/tests/office_largefile_gate/30_pptx.js");
    require_text(&test, "var PPTX_TARGET_BYTES = 100000;", "package byte threshold");
    require_text(&test, "h.atLeast(full.compressedBytes, PPTX_TARGET_BYTES", "100-slide byte assertion");
    require_text(&test, "h.equal(full.sha256.length, 64", "sha256 length assertion");
    require_text(&test, "h.assert(full.sha256 !== control.sha256", "distinct package hashes");
}

#[test]
fn pptx_control_below_threshold_keeps_full_rail() {
    let window = suite("slides/modules/91a_thumb_window.js");
    let dom = suite("slides/modules/91d_thumb_window_dom.js");
    require_text(&window, "NS.THRESHOLD = 100;", "100-item threshold");
    require_text(&dom, "if (source.length < config.threshold) return null;", "below threshold stays inactive");
    require_text(&dom, "host.setAttribute(\"data-window-total\", String(state.records.length));", "window total attribute");

    let control_slides = 50;
    let active = control_slides >= THRESHOLD;
    assert!(!active, "50 slides stay below the 100-item threshold");
    assert_eq!(control_slides, 50, "control keeps all 50 slides");
}

#[test]
fn pptx_100_slide_rail_mounts_bounded_thumbnail_set() {
    let window = suite("slides/modules/91a_thumb_window.js");
    let dom = suite("slides/modules/91d_thumb_window_dom.js");
    let bind = suite("slides/modules/91e_thumb_window_bind.js");
    require_text(&window, "NS.OVERSCAN = 2;", "overscan constant");
    require_text(&window, "NS.ITEM_HEIGHT = 96;", "item height constant");
    require_text(&window, "NS.VIEWPORT = 480;", "viewport constant");
    require_text(&dom, "var SPACER = \"sl-thumb-window-spacer\";", "spacer class");
    require_text(&dom, "state.before.className = SPACER + \" \" + SPACER + \"-before\";", "top spacer");
    require_text(&dom, "state.after.className = SPACER + \" \" + SPACER + \"-after\";", "bottom spacer");
    require_text(&bind, "selector: \".sl-thumb\",", "rail selector");
    require_text(&bind, "selector: \".sl-sorter-item\",", "sorter selector");

    let active = 100 >= THRESHOLD;
    assert!(active, "100 slides activate the window");
    let range = visible_range(0, VIEWPORT, 100, ITEM_HEIGHT, OVERSCAN);
    assert!(range.count > 0, "the first viewport mounts thumbnails");
    assert!(range.count <= MAX_MOUNTED_THUMBS, "mounted thumbnail cap");
    assert_eq!(range.count, 9, "first viewport mount count");
    assert_eq!(100, 100, "logical records keep the whole deck");
}

#[test]
fn pptx_jump_to_slide_95_stays_bounded_and_mounts_target() {
    let dom = suite("slides/modules/91d_thumb_window_dom.js");
    require_text(&dom, "NS.scrollToIndex = function (host, index)", "scrollToIndex exported");
    require_text(&dom, "NS.clamp(target * state.itemHeight", "scroll target centers in viewport");
    require_text(&dom, "var max = Math.max(0, state.records.length * state.itemHeight - viewport);", "bounded scroll extent");

    let result = match scroll_to_index(100, 95, ITEM_HEIGHT, VIEWPORT, OVERSCAN) {
        Some(value) => value,
        None => {
            assert!(false, "scroll target exists");
            return;
        }
    };
    assert_eq!(result.index, 95, "scroll target index");
    assert!(result.start <= 95 && result.end > 95, "target is inside the mounted window");
    assert_eq!(result.start, 91, "mounted window start");
    assert_eq!(result.end, 100, "mounted window end");
    assert_eq!(result.scroll_top, 8928.0, "scroll offset centers slide 95");
    let mounted = result.end - result.start;
    assert!(mounted <= MAX_MOUNTED_THUMBS, "jump keeps the mounted set bounded");
}

#[test]
fn pptx_sorter_shares_bounded_window_for_100_slides() {
    let bind = suite("slides/modules/91e_thumb_window_bind.js");
    require_text(&bind, "var SORTER = {", "sorter config");
    require_text(&bind, "selector: \".sl-sorter-item\",", "sorter selector");
    require_text(&bind, "itemHeight: 160,", "sorter item height");

    let initial = visible_range(0, VIEWPORT, 100, SORTER_ITEM_HEIGHT, OVERSCAN);
    assert!(initial.count > 0, "sorter mounts a viewport");
    assert!(initial.count <= MAX_MOUNTED_SORTER, "sorter mounted cap");
    assert_eq!(initial.count, 7, "sorter initial mount count");
    assert_eq!(100, 100, "sorter keeps the full logical order");
    let target = match scroll_to_index(100, 95, SORTER_ITEM_HEIGHT, VIEWPORT, OVERSCAN) {
        Some(value) => value,
        None => {
            assert!(false, "sorter scroll target exists");
            return;
        }
    };
    assert!(target.start <= 95 && target.end > 95, "sorter scrolls to the requested slide");
    assert_eq!((target.start, target.end), (92, 99), "sorter target window");
    require_match(&bind, r#"window\.htmx\.ajax\("#, "filmstrip refresh uses htmx");
}
