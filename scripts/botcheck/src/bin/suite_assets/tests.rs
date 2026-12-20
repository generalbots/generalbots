use crate::checks;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        loop {
            let serial = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "botcheck-suite-assets-{}-{serial}",
                std::process::id()
            ));
            match fs::create_dir(&root) {
                Ok(()) => return Self(root),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create test fixture: {error}"),
            }
        }
    }

    fn put(&self, path: &str, text: impl AsRef<[u8]>) {
        let file = self.0.join(path);
        fs::create_dir_all(file.parent().expect("fixture parent"))
            .expect("create fixture directories");
        fs::write(file, text).expect("write fixture");
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn output(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).expect("UTF-8 output")
}

#[test]
fn reduced_motion_lists_only_animated_files_missing_the_media_query() {
    let fixture = Fixture::new();
    fixture.put("z.css", "h1 { transition: opacity 1s; }");
    fixture.put("a.css", "@keyframes spin {}");
    fixture.put(
        "ok.css",
        "h1 { animation: spin 1s; } @media (prefers-reduced-motion: reduce) {}",
    );
    fixture.put("static.css", "h1 { color: red; }");
    fixture.put("vendor/z.css", "h1 { transition: opacity 1s }");

    let mut out = Vec::new();
    assert_eq!(
        checks::reduced_motion(&fixture.0, &mut out).expect("run check"),
        1
    );
    assert_eq!(
        output(out),
        "FAIL: 2 animated CSS file(s) missing prefers-reduced-motion\na.css\nz.css\n"
    );

    fixture.put("a.css", "");
    fixture.put("z.css", "");
    let mut out = Vec::new();
    assert_eq!(
        checks::reduced_motion(&fixture.0, &mut out).expect("run check"),
        0
    );
    assert_eq!(
        output(out),
        "OK: 1 animated suite CSS files honor prefers-reduced-motion\n"
    );
}

#[test]
fn inline_handlers_reports_a_budget_failure_and_excludes_vendor() {
    let fixture = Fixture::new();
    fixture.put(
        "handlers.html",
        "<button OnClick=\"go()\" onblur='ignored()'></button>\n".repeat(1196),
    );
    fixture.put(
        "vendor/handlers.html",
        "<button onclick=\"quiet()\"></button>\n".repeat(1300),
    );

    let mut out = Vec::new();
    assert_eq!(
        checks::inline_handlers(&fixture.0, &mut out).expect("run check"),
        0
    );
    assert_eq!(
        output(out),
        "Inline on* handlers in suite HTML (non-vendor): 1196 (budget 1196)\n  1196  handlers.html\nOK: inline handler count within budget\n"
    );

    fixture.put("over.html", b"<input oncl\xffick= \"go()\">");
    let mut out = Vec::new();
    assert_eq!(
        checks::inline_handlers(&fixture.0, &mut out).expect("run check"),
        1
    );
    assert_eq!(
        output(out),
        "Inline on* handlers in suite HTML (non-vendor): 1197 (budget 1196)\n  1196  handlers.html\n     1  over.html\nFAIL: inline handler count increased above budget (1197 > 1196)\n"
    );
}

#[test]
fn duplicate_scripts_counts_query_variants_in_vendor_and_skips_external_urls() {
    let fixture = Fixture::new();
    fixture.put(
        "vendor/page.html",
        r#"
<script src="z.js?one"></script>
<SCRIPT SRC='a.js'></SCRIPT>
<script src="z.js?two"></script>
<script src="a.js"></script>
<script src="https://cdn.example/lib.js"></script>
<script src="https://cdn.example/lib.js?second"></script>
<script src="//cdn.example/lib.js"></script>
<script src="//cdn.example/lib.js?second"></script>
"#,
    );
    fixture.put("separate.html", r#"<script src="a.js"></script>"#);

    let mut out = Vec::new();
    assert_eq!(
        checks::duplicate_scripts(&fixture.0, &mut out).expect("run check"),
        1
    );
    let page = fixture.0.join("vendor/page.html");
    assert_eq!(
        output(out),
        format!(
            "{}: z.js loaded 2 times\n{}: a.js loaded 2 times\nduplicate first-party scripts: 2\n",
            page.display(),
            page.display()
        )
    );

    fixture.put("vendor/page.html", "");
    let mut out = Vec::new();
    assert_eq!(
        checks::duplicate_scripts(&fixture.0, &mut out).expect("run check"),
        0
    );
    assert_eq!(output(out), "duplicate first-party scripts: 0\n");
}

#[test]
fn js_size_counts_universal_newlines_and_does_not_scan_exclusions() {
    let fixture = Fixture::new();
    fixture.put("limit.js", "x\r\n".repeat(450));
    fixture.put("vendor/vendor.js", "x\n".repeat(500));
    fixture.put("node_modules/dep.js", "x\n".repeat(500));
    fixture.put("backup.bak.js", "x\n".repeat(500));
    fixture.put("stronger.mjs", "x\n".repeat(500));

    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        checks::js_size(&fixture.0, &mut out, &mut err).expect("run check"),
        0
    );
    assert_eq!(
        output(out),
        format!(
            "OK: no JS module under {} exceeds 450 lines\n",
            fixture.0.display()
        )
    );
    assert!(err.is_empty());

    fixture.put("over.js", "x\r".repeat(451));
    fixture.put(".js", "x\n".repeat(452));
    let mut out = Vec::new();
    assert_eq!(
        checks::js_size(&fixture.0, &mut out, &mut err).expect("run check"),
        1
    );
    let root = &fixture.0;
    assert_eq!(
        output(out),
        format!(
            "452\t{}\n451\t{}\n",
            root.join(".js").display(),
            root.join("over.js").display()
        )
    );
    assert_eq!(
        output(err),
        format!(
            "FAIL: 2 JS module(s) under {} exceed 450 lines\n",
            root.display()
        )
    );

    let missing = root.join("missing");
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
        checks::js_size(&missing, &mut out, &mut err).expect("run check"),
        2
    );
    assert!(out.is_empty());
    assert_eq!(
        output(err),
        format!("FAIL: suite root not found: {}\n", missing.display())
    );
}

fn repo_text(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn sheet_first_window_pending_and_open_generation_contracts() {
    let pipeline = repo_text("botui/ui/suite/sheet/js/constants/05b_open_pipeline.js");
    assert!(
        pipeline.contains("if (meta.pending === true || meta.status === \"pending\" ||"),
        "coversFirstViewport must reject a pending first tile"
    );
    assert!(
        pipeline.contains("Array.isArray(sheet.worksheets) && sheet.worksheets.length > 0"),
        "an empty workbook model cannot cover the first viewport"
    );
    assert!(
        pipeline.contains("grid.viewportHeight === 0")
            && pipeline.contains("grid.viewportWidth === 0"),
        "an unlaid grid must use the default first viewport"
    );

    let cache = repo_text(
        "botui/ui/suite/sheet/js/modules-sheet-advanced/46_window_cache.js",
    );
    assert!(
        cache.contains("if (meta.pending || (!meta.complete")
            && cache.contains("if (prior && prior.pending)"),
        "pending tiles must never be cached or answered 304 from a partial copy"
    );
    assert!(
        cache.contains("var partial = body.status === \"partial\"")
            && cache.contains("continuation: meta.continuation")
            && cache.contains("}, prior);"),
        "partial status and continuation must survive caching"
    );

    let geometry = repo_text("botui/ui/suite/sheet/js/constants/02_grid_geometry.js");
    assert!(
        geometry.contains("self.pendingRange") && geometry.contains("data.status === \"pending\""),
        "pending range responses must not be deduplicated as complete"
    );
    assert!(
        geometry
            .split("VirtualGrid.invalidateAllCells = function () {")
            .nth(1)
            .is_some_and(|rest| rest[..rest.find("};").unwrap_or(rest.len())].contains("this.pendingRange = null")),
        "invalidateAllCells must clear pendingRange"
    );

    let boot = repo_text("botui/ui/suite/sheet/sheet-inline/02_boot.js");
    assert!(
        boot.contains("existing.key === options.key && existing.state === 'pending'")
            && boot.contains("existing.cancel()")
            && boot.contains("_controller.abort()"),
        "per-window opens deduplicate, cancel and abort superseded requests"
    );
    assert!(
        boot.contains("isSheetOpenCurrent(inst, openToken, options.target)"),
        "stale open responses must not bind"
    );

    let drive = repo_text("botui/ui/suite/drive/modules/02_api.js");
    assert!(
        drive.contains("other.state === \"loading\"") && drive.contains("other.cancel()"),
        "a new drive sheet open cancels a still-loading sheet window"
    );
    assert!(
        drive.contains("controller = null;")
            && drive
                .split("entry.reload = function () {")
                .nth(1)
                .is_some_and(|rest| rest[..rest.find("var request = fetch").unwrap_or(rest.len())].contains("controller.abort()")),
        "reload aborts the prior request before starting a new generation"
    );

    let deeplink = repo_text("botui/ui/suite/sheet/sheet-inline/03_deeplink.js");
    assert!(
        deeplink.contains("existingEntry.state !== 'cancelled'")
            && deeplink.contains("beginSheetOpen")
            && deeplink.contains("isSheetOpenCurrent"),
        "deep links deduplicate an existing entry and drop stale fetch replies"
    );

    let sheet_boot = repo_text("botui/ui/suite/sheet/js/constants/06_boot.js");
    let covers_at = sheet_boot
        .find("coversFirstViewport(loaded, grid")
        .expect("boot covers check");
    let init_at = sheet_boot
        .find("grid.init(host);")
        .expect("boot grid init");
    assert!(covers_at < init_at, "boot decides skipFirstRange before grid.init");
    assert!(
        sheet_boot.contains("prime(loaded, grid, { worksheetIndex: bootIndex"),
        "boot primes the resolved worksheet index"
    );

    let sidebar = repo_text("botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js");
    assert!(
        sidebar.contains("coversFirstViewport(loaded, VG")
            && sidebar.contains("prime(loaded, VG, { worksheetIndex: wsIndex"),
        "render skips only a covering tile and primes the active worksheet"
    );

    let html = repo_text("botui/ui/suite/sheet/sheet.html");
    let cache_at = html.find("46_window_cache.js").expect("window cache script");
    let boot_at = html.find("constants/06_boot.js").expect("boot script");
    assert!(cache_at < boot_at, "window cache installs before sheet boot");
}

#[test]
fn first_window_markers_bound_caps_and_deep_rows_in_rust() {
    let book = repo_text(
        "botserver/crates/botsheet/src/storage/xlsx_first_window_book.rs",
    );
    assert!(
        book.contains("marker_counter_counts_split_markers_for_several_chunk_sizes")
            && book.contains("preflight_counts_attribute_free_and_self_closing_tags_without_prefix_false_positives")
            && book.contains("MarkerCounter::new(b\"row\")")
            && book.contains("MarkerCounter::new(b\"c\")"),
        "preflight markers must count attribute-free tags with a name boundary"
    );
    let import = repo_text("botserver/crates/botsheet/src/storage/import/xlsx.rs");
    assert!(
        import.contains("check_full_grid(bytes, budget.max_rows)?;")
            && import.contains("parse_xlsx_to_worksheets_after_preflight"),
        "import row preflight must match attribute-free rows"
    );
    let scan = repo_text(
        "botserver/crates/botsheet/src/storage/xlsx_first_window_scan.rs",
    );
    assert!(
        scan.contains("if col > range.end_col {")
            && scan.contains("let remaining = MAX_CELL_TEXT.saturating_sub(target.len());"),
        "empty-cell continuation and byte-bounded text truncation stay intact"
    );
    let first = repo_text(
        "botserver/crates/botsheet/src/storage/xlsx_first_window.rs",
    );
    assert!(
        first.contains("let next_row = if pending {")
            && first.contains("shared_text_truncated"),
        "pending continuation takes precedence and shared-string truncation is reported"
    );
}
