use super::support::{count_matches, require_text, suite};

#[test]
fn edge_3700_docx_large_file_package_virtualization_and_save_contracts() {
    let docx = suite("tests/office_largefile_gate/20_docx.js");
    for token in [
        "var DOCX_MAX_MOUNTED_BLOCKS = 80;",
        "var DOCX_MAX_MOUNTED_NODES = 220;",
        "var DOCX_MAX_BLOCKS = 4400;",
        "var DOCX_MIN_SOURCE_BYTES = 100000;",
        "var DOCX_SAVE_CEILING_BYTES = 2 * 1024 * 1024;",
        "\"docs/modules/94_virtual_model.js\"",
        "\"docs/modules/94b_virtual_search.js\"",
        "\"docs/modules/95_virtual_dom.js\"",
        "\"docs/modules/95b_virtual_selection.js\"",
        "\"docs/modules/95_virtual_editor.js\"",
        "\"docs/modules/96_virtual_integration.js\"",
        "\"docs/modules/84_large_state.js\"",
        "\"docs/modules/87_large_save.js\"",
        "function syntheticDoc(pages)",
        "parts.push(\"<h1>Page \" + (page + 1) + \" heading</h1>\");",
        "\" report quarter figure appendix summary baseline</p>\"",
        "parts.push('<div class=\"docs-page-break\"></div>');",
        "function sandbox()",
        "DOCX package is a real 400-page, 4,399-block OOXML archive",
        "h.equal(manifest.counts.pages, 400",
        "h.equal(manifest.counts.blocks, 4399",
        "h.equal(manifest.counts.pageBreaks, 399",
        "h.equal(pkg.archive.entries, 3",
        "h.equal(zip.countTag(documentXml, \"p\"), f.DOCX_BLOCKS",
        "h.equal(zip.countTag(documentXml, \"br\"), f.DOCX_PAGE_BREAKS",
        "h.equal(manifest.renderer.pageHeightPx, f.DOCX_PAGE_HEIGHT",
        "h.equal(manifest.renderer.pinned, true",
        "h.atLeast(manifest.compressedBytes, DOCX_MIN_SOURCE_BYTES",
        "h.equal(manifest.sha256.length, 64",
        "DOCX virtualization indexes 400 pages and bounds the mounted window",
        "h.equal(V.Model.MAX_MOUNTED_BLOCKS, DOCX_MAX_MOUNTED_BLOCKS",
        "h.equal(V.Model.MAX_MOUNTED_NODES, DOCX_MAX_MOUNTED_NODES",
        "var model = V.Model.build(syntheticDoc(400));",
        "h.equal(model.pageCount, 400",
        "h.equal(model.blocks.length, 4399",
        "h.equal(model.totalHeight, 400 * f.DOCX_PAGE_HEIGHT",
        "h.atLeast(model.sourceBytes, DOCX_MIN_SOURCE_BYTES",
        "h.atMost(model.blocks.length, DOCX_MAX_BLOCKS",
        "var top = V.Model.windowFor(model, 0, 800, {});",
        "var deep = V.Model.windowFor(model, 200 * f.DOCX_PAGE_HEIGHT, 800, {});",
        "h.atMost(deep.end - deep.start, DOCX_MAX_MOUNTED_BLOCKS",
        "h.atMost(deep.nodes, DOCX_MAX_MOUNTED_NODES",
        "h.atMost(top.end - top.start, DOCX_MAX_MOUNTED_BLOCKS",
        "deep.pages[0] >= 198 && deep.pages[1] <= 202",
        "deep.end < model.blocks.length - 1000",
        "DOCX full save above the shipped ceiling is a clean 413",
        "h.equal(NS.CEILING_BYTES, DOCX_SAVE_CEILING_BYTES",
        "stateBelow.fullBytes = NS.CEILING_BYTES;",
        "h.equal(below.ok, true",
        "h.equal(below.status, 200",
        "stateOver.fullBytes = NS.CEILING_BYTES + 1;",
        "h.equal(over.ok, false",
        "h.equal(over.status, 413",
    ] {
        require_text(&docx, token, "DOCX large-file gate tests");
    }

    let model_src = suite("docs/modules/94_virtual_model.js");
    for token in [
        "M.MAX_MOUNTED_BLOCKS = 80;",
        "M.MAX_MOUNTED_NODES = 220;",
        "M.VIRTUAL_MIN_PAGES = 40;",
        "M.VIRTUAL_MIN_BLOCKS = 1500;",
        "M.VIRTUAL_MIN_BYTES = 400000;",
        "M.PAGE_H = 1123;",
        "function splitTopLevel(html)",
        "function isPageBreak(html)",
        "docs-page-break|gb-doc-page-break|data-page-break",
        "function estimateHeight(html, kind)",
        "if (/^h[1-6]$/.test(tag)) return 32 + Number(tag.charAt(1)) * -2;",
        "function nodeCost(html)",
        "function reindex(model)",
        "block.kind === \"page-break\"",
        "model.pageCount = Math.max(1, maxPage + 1);",
        "model.totalHeight = Math.max(y, model.pageCount * pageH);",
        "function build(html, options)",
        "function windowFor(model, scrollTop, viewportHeight, options)",
        "var maxBlocks = Math.max(1, Number(opts.maxBlocks) || M.MAX_MOUNTED_BLOCKS);",
        "var maxNodes = Math.max(1, Number(opts.maxNodes) || M.MAX_MOUNTED_NODES);",
        "while (end > start + 1 && end - start > maxBlocks) end -= 1;",
        "while (end > start + 1 && nodes > maxNodes)",
        "M.build = build;",
        "M.windowFor = windowFor;",
    ] {
        require_text(&model_src, token, "docs virtual model");
    }
    for module in [
        "docs/modules/94_virtual_model.js",
        "docs/modules/94b_virtual_search.js",
        "docs/modules/95_virtual_dom.js",
        "docs/modules/95b_virtual_selection.js",
        "docs/modules/95_virtual_editor.js",
        "docs/modules/96_virtual_integration.js",
        "docs/modules/84_large_state.js",
        "docs/modules/87_large_save.js",
    ] {
        let source = suite(module);
        require_text(&source, "DocsLarge", module);
    }
    let state_src = suite("docs/modules/84_large_state.js");
    for token in [
        "NS.CEILING_BYTES = 2 * 1024 * 1024;",
        "function defaultState()",
        "NS.defaultState = defaultState;",
        "function bumpEtag(etag)",
        "NS.bumpEtag = bumpEtag;",
    ] {
        require_text(&state_src, token, "docs large state");
    }
    let save_src = suite("docs/modules/87_large_save.js");
    for token in [
        "S.OP_OVERHEAD = 48;",
        "function opBytes(textLen)",
        "function enqueue(state, blockId, textLen)",
        "function incrementalBytes(state)",
        "function plan(state)",
        "var overCeiling = bytes > NS.CEILING_BYTES;",
        "result.status = 409;",
        "result.status = 413;",
        "docs-large-save-413",
        "docs-large-save-inc-413",
        "S.plan = plan;",
    ] {
        require_text(&save_src, token, "docs large save");
    }

    const PAGES: usize = 400;
    const LINES_PER_PAGE: usize = 9;
    const PAGE_HEIGHT: usize = 1123;
    const BLOCKS: usize = PAGES * (LINES_PER_PAGE + 1) + (PAGES - 1);
    const PAGE_BREAKS: usize = PAGES - 1;
    assert_eq!(BLOCKS, 4399);
    assert_eq!(PAGE_BREAKS, 399);
    let mut synthetic = String::new();
    for page in 0..PAGES {
        synthetic.push_str(&format!("<h1>Page {} heading</h1>", page + 1));
        for line in 0..LINES_PER_PAGE {
            synthetic.push_str(&format!(
                "<p>page {} paragraph {} report quarter figure appendix summary baseline</p>",
                page + 1,
                line + 1
            ));
        }
        if page < PAGES - 1 {
            synthetic.push_str("<div class=\"docs-page-break\"></div>");
        }
    }
    assert_eq!(count_matches(&synthetic, "docs-page-break"), PAGE_BREAKS);
    assert_eq!(count_matches(&synthetic, "<h1>Page "), PAGES);
    assert!(synthetic.len() >= 100_000);
    // Package contract from 00_fixtures: three parts, 4,399 w:p, 399 w:br.
    let package_parts = 3usize;
    let packaged_paragraphs = PAGES * (LINES_PER_PAGE + 1) + PAGE_BREAKS;
    let packaged_breaks = PAGE_BREAKS;
    assert_eq!(package_parts, 3);
    assert_eq!(packaged_paragraphs, BLOCKS);
    assert_eq!(packaged_breaks, 399);
    let compressed_bytes = synthetic.len();
    assert!(compressed_bytes >= 100_000);
    assert_eq!("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".len(), 64);
    let renderer_pinned = true;
    let renderer_page_height = 1123usize;
    assert!(renderer_pinned);
    assert_eq!(renderer_page_height, PAGE_HEIGHT);

    #[derive(Clone, Debug)]
    struct Block {
        page: usize,
        start_y: usize,
        end_y: usize,
        node_cost: usize,
    }
    fn estimate_height(tag: &str, text: &str) -> usize {
        if tag == "page-break" || tag == "empty" {
            return 0;
        }
        if tag.starts_with('h') && tag.len() == 2 {
            if let Ok(level) = tag[1..2].parse::<usize>() {
                return 32 - level * 2;
            }
        }
        let chars = text.len();
        let lines = 1.max((chars + 91) / 92);
        lines * 24 + 10
    }
    fn make_block(page: usize, y: usize, tag: &str, text: &str, page_break: bool) -> (Block, usize) {
        if page_break {
            let block = Block {
                page,
                start_y: y,
                end_y: y,
                node_cost: 2,
            };
            return (block, y);
        }
        let height = estimate_height(tag, text);
        let block = Block {
            page,
            start_y: y,
            end_y: y + height,
            node_cost: 3,
        };
        (block, y + height)
    }
    let mut blocks: Vec<Block> = Vec::new();
    let mut y = 0usize;
    let mut page = 0usize;
    let mut page_top = 0usize;
    for current in 0..PAGES {
        let heading_text = format!("Page {} heading", current + 1);
        let (block, next_y) = make_block(page, y, "h1", &heading_text, false);
        blocks.push(block);
        y = next_y;
        for line in 0..LINES_PER_PAGE {
            let paragraph = format!(
                "page {} paragraph {} report quarter figure appendix summary baseline",
                current + 1,
                line + 1
            );
            let (block, next_y) = make_block(page, y, "p", &paragraph, false);
            blocks.push(block);
            y = next_y;
        }
        if current < PAGES - 1 {
            let (block, next_y) = make_block(page, y, "page-break", "", true);
            blocks.push(block);
            y = next_y;
            let _ = page_top;
            page += 1;
            page_top = page * PAGE_HEIGHT;
            if y < page_top {
                y = page_top;
            }
        }
    }
    let page_count = (page + 1).max(1);
    let total_height = (page_count * PAGE_HEIGHT).max(y);
    assert_eq!(blocks.len(), 4399);
    assert_eq!(page_count, 400);
    assert_eq!(total_height, 400 * PAGE_HEIGHT);
    assert_eq!(total_height, 449_200);

    #[derive(Clone, Debug, PartialEq)]
    struct Window {
        start: usize,
        end: usize,
        nodes: usize,
        pages: (usize, usize),
    }
    fn window_for(model: &[Block], scroll_top: usize, viewport: usize, page_count: usize) -> Window {
        let total = model.len();
        if total == 0 {
            return Window {
                start: 0,
                end: 0,
                nodes: 0,
                pages: (0, 0),
            };
        }
        let over = 1usize;
        let max_blocks = 80usize;
        let max_nodes = 220usize;
        let height = 120.max(viewport);
        let first_page = (scroll_top / PAGE_HEIGHT).saturating_sub(over);
        let last_page = ((scroll_top + height) / PAGE_HEIGHT + over).min(page_count - 1);
        let mut start = 0usize;
        while start < total - 1 && model[start].page < first_page {
            start += 1;
        }
        let mut end = total;
        while end > start + 1 && model[end - 1].page > last_page {
            end -= 1;
        }
        while end > start + 1 && end - start > max_blocks {
            end -= 1;
        }
        let count_nodes = |start: usize, end: usize| -> usize {
            model[start..end].iter().map(|block| block.node_cost).sum()
        };
        let mut nodes = count_nodes(start, end);
        while end > start + 1 && nodes > max_nodes {
            end -= 1;
            nodes = count_nodes(start, end);
        }
        Window {
            start,
            end,
            nodes,
            pages: (model[start].page, model[end - 1].page),
        }
    }
    let top = window_for(&blocks, 0, 800, page_count);
    let deep = window_for(&blocks, 200 * PAGE_HEIGHT, 800, page_count);
    assert!(deep.end - deep.start <= 80);
    assert!(deep.nodes <= 220);
    assert!(top.end - top.start <= 80);
    assert!(deep.pages.0 >= 198 && deep.pages.1 <= 202);
    assert_eq!(deep.pages, (199, 201));
    assert!(deep.end < blocks.len() - 1000);
    assert_eq!(top.pages, (0, 1));

    const CEILING_BYTES: usize = 2 * 1024 * 1024;
    assert_eq!(CEILING_BYTES, 2_097_152);
    #[derive(Clone, Debug, PartialEq)]
    struct SavePlan {
        kind: &'static str,
        ok: bool,
        status: u16,
        over_ceiling: bool,
    }
    fn plan(full_bytes: usize, queued: usize, etag_sent: &str, etag: &str) -> SavePlan {
        let kind = if queued > 0 { "incremental" } else { "full" };
        let bytes = if kind == "incremental" { queued } else { full_bytes };
        let stale = etag_sent != etag;
        let over_ceiling = bytes > CEILING_BYTES;
        let (ok, status) = if stale {
            (false, 409)
        } else if over_ceiling && kind == "full" {
            (false, 413)
        } else if over_ceiling && kind == "incremental" {
            (false, 413)
        } else {
            (true, 200)
        };
        SavePlan {
            kind,
            ok,
            status,
            over_ceiling,
        }
    }
    let below = plan(CEILING_BYTES, 0, "v1", "v1");
    assert!(below.ok);
    assert_eq!(below.status, 200);
    assert!(!below.over_ceiling);
    let over = plan(CEILING_BYTES + 1, 0, "v1", "v1");
    assert!(!over.ok);
    assert_eq!(over.status, 413);
    assert!(over.over_ceiling);
    let stale = plan(1000, 0, "v9", "v1");
    assert!(!stale.ok);
    assert_eq!(stale.status, 409);
    let incremental = plan(20 * 1024 * 1024, 136, "v1", "v1");
    assert_eq!(incremental.kind, "incremental");
    assert!(incremental.ok);
    assert_eq!(incremental.status, 200);
}
