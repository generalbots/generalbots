#![cfg(feature = "site")]

use serde_json::{json, Value};
use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

type TestResult = Result<(), Box<dyn std::error::Error>>;

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn create() -> io::Result<Self> {
        let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
        let path =
            env::temp_dir().join(format!("botcheck-content-{}-{serial}", std::process::id()));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    fn write(&self, relative: &str, contents: &str) -> io::Result<()> {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, contents)
    }

    fn read(&self, relative: &str) -> io::Result<String> {
        fs::read_to_string(self.0.join(relative))
    }

    fn run(&self) -> io::Result<Output> {
        Command::new(env!("CARGO_BIN_EXE_prepare-content"))
            .arg(&self.0)
            .output()
    }

    fn write_editions(&self) -> io::Result<()> {
        for book in ["lite", "standard", "ops", "dev"] {
            let long = vec!["word"; 300].join(" ");
            let data = json!({
                "parts": [{"titles": {"en": "Opening"}, "pages": [
                    {"slug": "start/home", "titles": {"en": format!("{book} résumé")}},
                    {"slug": "reference/guide", "titles": {"en": "Guide"}}
                ]}],
                "page_content": {
                    "start/home": {"en": "   First sentence! [Guide](../reference/guide.md#intro) [Unknown](../missing.md)\n\n## Héllo 世界!   "},
                    "reference/guide": {"en": long}
                }
            });
            self.write(&format!("editions/{book}/toc.json"), &data.to_string())?;
        }
        Ok(())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn prepares_edition_legacy_navigation_and_assets() -> TestResult {
    let fixture = Fixture::create()?;
    fixture.write_editions()?;
    fixture.write(
        "src/SUMMARY.md",
        "# Summary\n[Opening](./chapter/README.md)\n[Duplicate](./chapter/README.md#heading)\n\n# Documentation\n- [Guide](./chapter/guide.md#guide)\n- [Ignored](https://example.org/ignored.md)\n- [Missing](./missing.md)\n",
    )?;
    fixture.write(
        "src/chapter/README.md",
        "---\r\nlegacy: true\r\n---\r\n\r\n# Superseded title\r\n\r\nOpening sentence. [Guide](./guide.md#intro) [Hidden](./unpublished.md) [Privacy](/privacy#use) [Picture](../assets/diagram.svg)\r\n\r\n# Promoted topic\r\n\r\n```md\r\n# Code sample\r\n```\r\n\r\n<a href=\"./guide.html\">Link</a>\r\n",
    )?;
    fixture.write("src/chapter/guide.md", "## Guide\n\nRelated chapter.\n")?;
    fixture.write("src/chapter/unpublished.md", "# Hidden\n")?;
    fixture.write("src/assets/diagram.svg", "<svg></svg>")?;
    fixture.write("site/public/assets/unmanaged.txt", "retained")?;
    fixture.write("site/src/content/lite/en/old.md", "stale")?;
    fixture.write("site/src/content/lite/en/keep.txt", "retained")?;
    fixture.write(
        "editions/absorbed.json",
        r#"{"owners":{"lite/start/home":["chapter/README.md"],"dev/unknown":["chapter/guide.md"]}}"#,
    )?;

    let outcome = fixture.run()?;
    assert!(outcome.status.success(), "{outcome:?}");
    let stdout = String::from_utf8(outcome.stdout)?;
    assert!(stdout.contains("lite: 2 pages, 1 parts"));
    assert!(stdout.contains("owner dev/unknown has no page in dev; no pointer"));
    assert!(stdout.contains("legacy: 2 pages, 2 parts"));
    assert!(stdout.contains("legacy: 1 chapters point at their owner page"));

    let home = fixture.read("site/src/content/lite/en/start__home.md")?;
    assert_eq!(
        home,
        "---\nbook: \"lite\"\ntitle: \"lite résumé\"\npart: \"Opening\"\npartIndex: 0\norder: 1\npageSlug: \"start/home\"\ndescription: \"First sentence!\"\nminutes: 1\nheadings: [{\"depth\": 2, \"text\": \"Héllo 世界!\", \"id\": \"héllo-世界\"}]\n---\n\nFirst sentence! [Guide](../reference/guide.html#intro) [Unknown](../missing.md)\n\n## Héllo 世界!\n"
    );
    let intro = fixture.read("site/src/content/legacy/en/chapter__index.md")?;
    assert!(!intro.contains("Superseded title"));
    assert!(intro.contains("movedTo: \"/lite/en/start/home.html\"\nmovedToTitle: \"lite résumé\"\nmovedToBook: \"lite\""));
    assert!(intro.contains("Opening sentence. [Guide](/chapter/guide.html#intro) Hidden [Privacy](https://generalbots.org/privacy#use) [Picture](/assets/diagram.svg)"));
    assert!(intro.contains("## Promoted topic\n\n```md\n# Code sample\n```"));
    assert!(intro.contains("<a href=\"/chapter/guide.html\">Link</a>"));
    assert!(fixture
        .read("site/src/content/lite/en/reference__guide.md")?
        .contains("minutes: 2"));
    assert!(!fixture.0.join("site/src/content/lite/en/old.md").exists());
    assert_eq!(
        fixture.read("site/src/content/lite/en/keep.txt")?,
        "retained"
    );
    assert_eq!(
        fixture.read("site/public/assets/diagram.svg")?,
        "<svg></svg>"
    );
    assert_eq!(
        fixture.read("site/public/assets/unmanaged.txt")?,
        "retained"
    );

    let nav_file = fixture.read("site/src/data/nav.json")?;
    let nav: Value = serde_json::from_str(&nav_file)?;
    assert_eq!(nav["locale"], "en");
    assert_eq!(nav["books"]["legacy"]["title"], "Reference");
    assert_eq!(nav["books"]["legacy"]["pageCount"], 2);
    assert_eq!(nav["books"]["legacy"]["parts"][0]["title"], "Front matter");
    assert_eq!(
        nav["books"]["legacy"]["parts"][1]["pages"][0]["href"],
        "/chapter/guide.html"
    );
    assert_eq!(nav["books"]["lite"]["title"], "lite résumé");
    assert!(nav_file.starts_with("{\n  \"locale\": \"en\",\n  \"books\": {\n    \"lite\""));

    let repeated = fixture.run()?;
    assert!(repeated.status.success(), "{repeated:?}");
    assert_eq!(fixture.read("site/src/data/nav.json")?, nav_file);
    assert_eq!(
        fixture.read("site/src/content/lite/en/start__home.md")?,
        home
    );
    Ok(())
}

#[test]
fn missing_optional_inputs_and_malformed_toc() -> TestResult {
    let fixture = Fixture::create()?;
    fixture.write_editions()?;
    let outcome = fixture.run()?;
    assert!(outcome.status.success(), "{outcome:?}");
    let nav = fixture.read("site/src/data/nav.json")?;
    let json: Value = serde_json::from_str(&nav)?;
    assert!(json["books"].get("legacy").is_none());
    assert!(!fixture.0.join("site/public/assets").exists());

    fixture.write("editions/dev/toc.json", "{broken")?;
    let outcome = fixture.run()?;
    assert_eq!(outcome.status.code(), Some(1), "{outcome:?}");
    let stderr = String::from_utf8(outcome.stderr)?;
    assert!(stderr.contains("editions/dev/toc.json"), "{stderr}");
    assert_eq!(fixture.read("site/src/data/nav.json")?, nav);
    Ok(())
}

#[cfg(unix)]
#[test]
fn asset_symlinks_cannot_escape_the_tree() -> TestResult {
    let fixture = Fixture::create()?;
    fixture.write_editions()?;
    fixture.write("private.txt", "outside assets")?;
    fs::create_dir_all(fixture.0.join("src/assets"))?;
    std::os::unix::fs::symlink("../../private.txt", fixture.0.join("src/assets/leak.txt"))?;

    let outcome = fixture.run()?;
    assert_eq!(outcome.status.code(), Some(1), "{outcome:?}");
    let stderr = String::from_utf8(outcome.stderr)?;
    assert!(
        stderr.contains("asset symlink resolves outside the asset tree"),
        "{stderr}"
    );
    assert!(!fixture.0.join("site/public/assets/leak.txt").exists());
    assert_eq!(fixture.read("private.txt")?, "outside assets");
    Ok(())
}
