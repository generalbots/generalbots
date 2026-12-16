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
