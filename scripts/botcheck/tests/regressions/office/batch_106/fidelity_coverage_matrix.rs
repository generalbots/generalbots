use super::support::{between, exists, read, require_text, repo_root};
use std::fs;

const FIXTURES: &str = "bottest/tests/fixtures/office-fidelity/";
const SYNTH: &str = "scripts/botcheck/src/bin/office-fidelity.rs";
const CONTRACT: &str = "bottest/tests/office_fidelity.rs";
const CORPUS: &str = "scripts/botcheck/tests/regressions/office/batch_102/corpus.rs";
const README: &str = "bottest/tools/fidelity/README.md";
const REPORT: &str = "scripts/botcheck/src/bin/office-fidelity.rs";
const MATRIX: &str = "scripts/botcheck/tests/regressions/office/batch_104/coverage.rs";
const HARNESS: &str = "scripts/botcheck/tests/regressions/office/batch_104/folder_root.rs";
const FUZZ_TARGET: &str = "fuzz/fuzz_targets/office_import.rs";
const FUZZ_CARGO: &str = "fuzz/Cargo.toml";
const FUZZ_STABLE: &str = "bottest/tests/fuzz_regressions.rs";
const SEED_DIR: &str = "fuzz/corpus/office_import";
const BOOK: &str = "botbook/src/07-user-interface/apps/office-fidelity.md";

fn contains(rel: &str, needle: &str, message: &str) {
    let src = read(rel);
    assert!(
        src.contains(needle),
        "{message} <{needle}> in {rel}"
    );
}

fn size_of(rel: &str) -> u64 {
    let path = repo_root().join(rel);
    match fs::metadata(&path) {
        Ok(meta) => meta.len(),
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            0
        }
    }
}

#[test]
fn offline_corpus_ships_fixtures_and_deterministic_generator() {
    for name in [
        "Alex_Rivera_Resume_Futuristic.docx",
        "Rice_and_Beans_Nutrition.pptx",
        "Painel_Financeiro_Completo.xlsx",
    ] {
        let size = size_of(&format!("{FIXTURES}{name}"));
        assert!(size > 1000, "{name} must be a non-empty fixture");
    }

    contains(
        SYNTH,
        "fn original_specs() -> Vec<Spec>",
        "feature-tagged original specs ship",
    );
    contains(SYNTH, "\"doc_a.docx\",", "DOCX spec is shipped");
    contains(SYNTH, "\"slides_b.pptx\",", "PPTX spec is shipped");
    contains(
        SYNTH,
        "\"nested/sheet_c.xlsx\",",
        "XLSX spec is shipped",
    );
    contains(
        SYNTH,
        "fn build_fixture(kind: &str, spec: &Spec)",
        "one builder per format is registered",
    );

    let synth = read(SYNTH);
    let docx_body = between(
        &synth,
        "fn build_docx_fixture(",
        "fn build_pptx_fixture(",
        "DOCX builder body",
    );
    let pptx_body = between(
        &synth,
        "fn build_pptx_fixture(",
        "fn build_xlsx_fixture(",
        "PPTX builder body",
    );
    let xlsx_body = between(
        &synth,
        "fn build_xlsx_fixture(",
        "fn build_fixture(",
        "XLSX builder body",
    );
    for body in [&docx_body, &pptx_body, &xlsx_body] {
        require_text(body, "ZipBuildEntry", "each builder returns stored ZIP entries");
    }
    require_text(
        &synth,
        "zip_stored(&entries",
        "builders emit deterministic stored ZIPs",
    );
    contains(SYNTH, "fn write_corpus(", "corpus writer is shipped");

    contains(
        CONTRACT,
        "pub const PPTX_FIXTURE: &str = \"Rice_and_Beans_Nutrition.pptx\";",
        "PPTX round-trip fixture is pinned",
    );
    contains(
        CONTRACT,
        "pub const DOCX_FIXTURE: &str = \"Alex_Rivera_Resume_Futuristic.docx\";",
        "DOCX round-trip fixture is pinned",
    );
    contains(
        CONTRACT,
        "#[path = \"office_fidelity/xlsx.rs\"]",
        "XLSX round-trip module is pinned",
    );
    contains(CONTRACT, "pub fn part_hashes(", "per-part comparison is shipped");

    let corpus = read(CORPUS);
    assert!(
        corpus.contains("pub fn doc_parts()")
            && corpus.contains("pub fn ppt_parts()")
            && corpus.contains("pub fn xlsx_parts()"),
        "all three corpus builders must ship"
    );
    for part in [
        "word/document.xml",
        "ppt/slides/slide1.xml",
        "xl/worksheets/sheet1.xml",
    ] {
        require_text(
            &corpus,
            &format!("\"{part}"),
            &format!("corpus must carry {part}"),
        );
    }
    contains(
        README,
        "how much structural fidelity survived?",
        "comparator scope is documented",
    );
}

#[test]
fn fidelity_comparator_and_coverage_matrix_ship_offline() {
    contains(
        README,
        "OOXML round-trip feature comparator (#2457)",
        "comparator is shipped",
    );
    for row in [
        "| DOCX | paragraphs, tables,",
        "| PPTX | slides, shapes, tables,",
        "| XLSX | sheets, rows, cells,",
    ] {
        contains(README, row, "feature schema row is shipped");
    }
    contains(
        REPORT,
        "\"# Office round-trip fidelity report (#2457)\"",
        "report renderer ships",
    );
    contains(
        REPORT,
        "\"## Feature differences\"",
        "per-feature diff section ships",
    );
    contains(
        REPORT,
        "\"| Path | Feature | Type | Original | Round-tripped | Score | Status |\"",
        "per-feature diff table ships",
    );

    contains(MATRIX, "fn build_matrix(results: &[ResultRow])", "matrix builder ships");
    contains(
        MATRIX,
        "for &(kind, features) in FEATURES",
        "matrix iterates the fixed feature schema",
    );
    for status in ["failing", "degraded", "supported", "untested"] {
        contains(
            MATRIX,
            &format!("\"{status}\".to_string()"),
            "status vocabulary is derived from evidence",
        );
    }
    contains(
        MATRIX,
        "let rows = build_matrix(&results);",
        "builder consumes recorded results",
    );
    contains(
        HARNESS,
        "#[path = \"ui_tests_batch_104/coverage.rs\"]",
        "coverage port is wired into the batch",
    );
    contains(HARNESS, "mod coverage;", "coverage module is declared");

    let matrix = read(MATRIX);
    assert!(matrix.len() > 1000, "matrix module must be non-trivial");
    for token in ["bucket.fail", "bucket.degraded", "bucket.pass"] {
        require_text(&matrix, token, &format!("matrix must account for {token}"));
    }
}

#[test]
fn importer_fuzz_entrypoint_seeded_corpus_and_pr_fallback_ship() {
    contains(FUZZ_TARGET, "#![no_main]", "libfuzzer binary is shipped");
    contains(
        FUZZ_TARGET,
        "fuzz_target!(|data: &[u8]| {",
        "fuzz entrypoint is shipped",
    );
    contains(
        FUZZ_TARGET,
        "botsheet::storage::import::import_spreadsheet_bytes(data, name",
        "real importer is the fuzz target",
    );
    contains(
        FUZZ_TARGET,
        "for name in [\"fuzz.xlsx\", \"fuzz.xls\", \"fuzz.ods\", \"fuzz.csv\", \"fuzz\"] {",
        "all importer labels are fuzzed",
    );
    contains(FUZZ_CARGO, "name = \"office_import\"", "office target is registered");
    contains(
        FUZZ_CARGO,
        "libfuzzer-sys = \"0.4\"",
        "libfuzzer dependency is shipped",
    );
    contains(FUZZ_CARGO, "cargo-fuzz = true", "detached fuzz package is shipped");

    let seed_path = repo_root().join(SEED_DIR);
    let entries = match fs::read_dir(&seed_path) {
        Ok(items) => items,
        Err(error) => {
            assert!(false, "{}: {error}", seed_path.display());
            return;
        }
    };
    let mut seeds: Vec<String> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "{}: {error}", seed_path.display());
                continue;
            }
        };
        let path = entry.path();
        let size = match fs::metadata(&path) {
            Ok(meta) => meta.len(),
            Err(_) => 0,
        };
        if size > 0 {
            seeds.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    assert!(
        seeds.len() >= 2,
        "at least two non-empty fuzz seeds must ship, found {}",
        seeds.len()
    );
    assert!(
        seeds.iter().any(|name| name == "sheet.csv")
            && seeds.iter().any(|name| name == "zip-magic.xlsx"),
        "expected office fuzz seeds must ship, found {}",
        seeds.join(" | ")
    );
    contains(
        FUZZ_STABLE,
        "const ROUNDS: usize = 256;",
        "PR fallback runs seeded mutations",
    );
    contains(
        FUZZ_STABLE,
        "office import: any byte sequence either imports or returns",
        "fail-closed importer property is documented",
    );
}

#[test]
fn four_browser_smoke_matrix_gap_is_disclosed() {
    let book = read(BOOK);
    require_text(
        &book,
        "| Cross-browser smoke matrix (Chrome, Firefox, Edge, Safari) for open/edit/save/export | Not implemented",
        "book must disclose the four-browser gap",
    );
    require_text(
        &book,
        "**That lab does not exist yet.**",
        "book must not claim the QA lab exists",
    );
    assert!(
        !exists("playwright.config.js") && !exists("playwright.config.ts"),
        "no repo-root browser-project config"
    );
    for rel in [
        "scripts/botcheck/tests/regressions/office/batch_102/corpus.rs",
        "scripts/botcheck/tests/regressions/office/batch_104/coverage.rs",
    ] {
        assert!(exists(rel), "migrated Rust office-fidelity harness module exists: {rel}");
    }
}
