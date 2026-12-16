#![cfg(feature = "site")]

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

struct Fixture(PathBuf);

impl Fixture {
    fn create() -> Result<Self, Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = env::temp_dir().join(format!("botcheck-site-{}-{stamp}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    fn write(&self, relative: &str, text: &str) -> io::Result<()> {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)
    }

    fn run(&self, binary: &str, args: &[&str]) -> io::Result<Output> {
        Command::new(binary)
            .args(args)
            .current_dir(&self.0)
            .output()
    }

    fn chapter(&self, file: &str, body: &str) -> io::Result<()> {
        self.write(
            file,
            &format!(
                r#"<!doctype html><html lang="en"><head><meta name="viewport"><title>Fixture · BotBook</title></head><body><h1>Fixture</h1>{body}</body></html>"#
            ),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn route_fixer_preserves_chapters_and_is_repeatable() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::create()?;
    fixture.write("dist/lite.html", "redirect")?;
    fixture.write("dist/lite/en.html", "landing")?;
    fixture.write("dist/lite/en/section/chapter.html", "chapter")?;
    fixture.write("dist/books.html", "books")?;
    fixture.write("dist/reference.html", "reference")?;
    fixture.write("dist/reference/index.html", "prior reference")?;
    fixture.write("dist/standalone.html", "standalone")?;

    let binary = env!("CARGO_BIN_EXE_fix-routes");
    let result = fixture.run(binary, &["dist"])?;
    assert!(result.status.success(), "{result:?}");
    for (path, text) in [
        ("lite/index.html", "redirect"),
        ("lite/en/index.html", "landing"),
        ("lite/en/section/chapter.html", "chapter"),
        ("books/index.html", "books"),
        ("reference/index.html", "reference"),
        ("standalone.html", "standalone"),
    ] {
        assert_eq!(fs::read_to_string(fixture.0.join("dist").join(path))?, text);
    }
    assert!(!fixture.0.join("dist/lite/en.html").exists());
    let repeat = fixture.run(binary, &["dist"])?;
    assert!(repeat.status.success(), "{repeat:?}");
    assert!(repeat.stdout.is_empty());
    Ok(())
}

#[test]
fn site_verifier_reports_pass_and_regressions() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = Fixture::create()?;
    let body = format!(
        "<div data-pagefind-body>{}<!-- <h1>comment</h1> --><script>'<h1>script</h1>'</script></div>",
        "é".repeat(350)
    );
    for (book, count) in [("lite", 60), ("standard", 60), ("ops", 60), ("dev", 56)] {
        fixture.chapter(&format!("dist/{book}/en/index.html"), "")?;
        for index in 0..count {
            fixture.chapter(&format!("dist/{book}/en/section/{index}.html"), &body)?;
        }
    }
    for index in 0..699 {
        fixture.chapter(&format!("dist/legacy/{index}.html"), "")?;
    }
    fixture.chapter(
        "dist/legacy/index.html",
        r#"<p data-page-slug="legacy/index" data-owner="/lite/en/section/0.html">
             <a href="../lite/en/section/0.html?one=1&amp;two=2#anchor">Guide</a>
             <a href="/reference/#anchor">Reference</a>
             <a href="//docs.example.org/missing.html">External</a>
           </p>"#,
    )?;
    fixture.chapter("dist/reference/index.html", "")?;
    fixture.write("dist/pagefind/pagefind.js", "")?;
    fixture.write(
        "dist/pagefind/pagefind-entry.json",
        r#"{"languages":{"en":{}}}"#,
    )?;
    fixture.write(
        "ledger.json",
        r#"{"owners":{"lite/section/0":["legacy/README.md","shadowed.md"]}}"#,
    )?;

    let binary = env!("CARGO_BIN_EXE_verify-site");
    let passing = fixture.run(binary, &["dist", "ledger.json"])?;
    assert!(passing.status.success(), "{passing:?}");
    let output = String::from_utf8(passing.stdout)?;
    assert!(output.contains("1/2 redistributed chapters"));
    assert!(output.contains("shadowed is a ledger row but no page renders it"));
    assert!(output.contains("verify-site: OK"));

    fixture.chapter(
        "dist/standard/en/section/0.html",
        &format!("<div data-pagefind-body>{}</div>", "é".repeat(349)),
    )?;
    fixture.chapter(
        "dist/legacy/index.html",
        r#"<p data-page-slug="legacy/index"><a href="../gone.html">Broken</a>[[TITLE]]</p>"#,
    )?;
    fixture.write(
        "dist/pagefind/pagefind-entry.json",
        r#"{"languages":{"fr":{}}}"#,
    )?;
    fs::remove_file(fixture.0.join("dist/pagefind/pagefind.js"))?;
    let failing = fixture.run(binary, &["dist", "ledger.json"])?;
    assert_eq!(failing.status.code(), Some(1), "{failing:?}");
    let output = String::from_utf8(failing.stdout)?;
    for expected in [
        "legacy/index.html: broken link ../gone.html",
        "legacy/index.html: contains forbidden text",
        "standard/en/section/0.html: chapter body is only 349 chars",
        "legacy/index: owner pointer",
        "pagefind/pagefind.js missing",
        "pagefind entry does not list the en language",
        "verify-site: FAILED with 6 error(s)",
    ] {
        assert!(output.contains(expected), "{output}");
    }
    Ok(())
}
