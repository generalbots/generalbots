use super::office_corpus::{build_all, structured_export, Fixture};
use super::office_export::build_xlsx;
use super::office_features::{feature_vector, score_vectors, FeatureVector, ScoreRow};
use super::office_pptx::{export_pptx, pptx_slide};
use super::office_zip::{
    read_stored_zip, read_stored_zip_local, read_u32, read_xml, Archive, ZipOptions, LOCAL_SIG,
};
use super::support::suite;

fn local_archive(bytes: &[u8]) -> Option<Archive> {
    match read_stored_zip_local(bytes, &ZipOptions::default()) {
        Ok(archive) => Some(archive),
        Err(error) => {
            assert!(false, "stored zip read failed: {error}");
            None
        }
    }
}

fn vectors_for(fixtures: &[Fixture]) -> Vec<FeatureVector> {
    let mut vectors = Vec::new();
    for fixture in fixtures {
        match feature_vector(fixture.kind, &fixture.archive) {
            Ok(vector) => vectors.push(vector),
            Err(error) => {
                assert!(false, "feature vector for {}: {error}", fixture.id);
            }
        }
    }
    vectors
}

fn expected_count(fixture: &Fixture, tag: &str) -> Option<usize> {
    for &(key, value) in fixture.counts {
        if key == tag {
            return Some(value);
        }
    }
    None
}

fn row<'a>(rows: &'a [ScoreRow], feature: &str) -> Option<&'a ScoreRow> {
    rows.iter()
        .find(|row| row.feature.as_str() == feature)
}

#[test]
fn corpus_package_integrity() {
    for fixture in build_all() {
        assert!(
            fixture.bytes.len() > 100,
            "{}: package must be non-empty",
            fixture.id
        );
        assert_eq!(
            read_u32(&fixture.bytes, 0),
            LOCAL_SIG,
            "{}: local header signature",
            fixture.id
        );
        assert!(
            fixture.archive.entries > 0,
            "{}: at least one OOXML part",
            fixture.id
        );
        for &part in fixture.parts {
            let ok = match fixture.archive.files.get(part) {
                Some(data) => !data.is_empty(),
                None => false,
            };
            assert!(ok, "{}: missing or empty part {part}", fixture.id);
        }
    }
}

#[test]
fn corpus_features_text_signatures_and_determinism() {
    let fixtures = build_all();
    let vectors = vectors_for(&fixtures);
    assert_eq!(vectors.len(), 8, "all eight corpus fixtures produce vectors");
    for (fixture, vector) in fixtures.iter().zip(vectors.iter()) {
        for &tag in fixture.tags {
            if tag == "text" {
                assert!(
                    vector.text.len() > 3,
                    "{}: text signature must be non-empty string",
                    fixture.id
                );
            } else {
                let seen = vector.count(tag);
                match expected_count(fixture, tag) {
                    Some(expected) => assert_eq!(
                        seen, expected,
                        "{}: {tag} expected {expected} but saw {seen}",
                        fixture.id
                    ),
                    None => assert!(
                        seen > 0,
                        "{}: {tag} expected positive but saw {seen}",
                        fixture.id
                    ),
                }
            }
        }
        assert!(vector.text.len() > 3, "{}: text signature sane", fixture.id);
        assert!(
            !vector.text.contains("undefined"),
            "{}: text must not contain 'undefined'",
            fixture.id
        );
        assert!(
            !vector.text.contains('\0'),
            "{}: text must not contain NUL bytes",
            fixture.id
        );
        for &needle in fixture.text_has {
            assert!(
                vector.text.contains(needle),
                "{}: text missing '{needle}'",
                fixture.id
            );
        }
        let score = score_vectors(vector, vector, fixture.kind);
        assert_eq!(
            score.overall, 1.0,
            "{}: identical vectors must score 1.0",
            fixture.id
        );
    }
}

#[test]
fn structural_score_detects_dropped_feature() {
    let fixtures = build_all();
    let vectors = vectors_for(&fixtures);
    let index = match fixtures
        .iter()
        .position(|fixture| fixture.id == "hb-docx-tables")
    {
        Some(found) => found,
        None => {
            assert!(false, "hb-docx-tables fixture present");
            return;
        }
    };
    let before = match vectors.get(index) {
        Some(vector) => vector,
        None => {
            assert!(false, "hb-docx-tables vector present");
            return;
        }
    };
    let mut after = before.clone();
    after.counts.insert("tables".to_string(), 0);
    let score = score_vectors(before, &after, "docx");
    let table_row = match row(&score.rows, "tables") {
        Some(found) => found,
        None => {
            assert!(false, "tables row present");
            return;
        }
    };
    assert_eq!(table_row.status, "dropped", "removed table reported dropped");
    assert_eq!(table_row.score, 0.0, "removed table scores zero");
    assert!(score.overall < 1.0, "overall score falls below 1.0");
}

#[test]
fn shipped_pptx_exporter_round_trips_tables_and_charts() {
    let fixtures = build_all();
    let vectors = vectors_for(&fixtures);
    let index = match fixtures
        .iter()
        .position(|fixture| fixture.id == "hb-pptx-table-chart")
    {
        Some(found) => found,
        None => {
            assert!(false, "hb-pptx-table-chart fixture present");
            return;
        }
    };
    let before = match vectors.get(index) {
        Some(vector) => vector,
        None => {
            assert!(false, "hb-pptx-table-chart vector present");
            return;
        }
    };
    let archive = match local_archive(&structured_export()) {
        Some(found) => found,
        None => return,
    };
    let after = match feature_vector("pptx", &archive) {
        Ok(vector) => vector,
        Err(error) => {
            assert!(false, "structured export vector: {error}");
            return;
        }
    };
    let score = score_vectors(before, &after, "pptx");
    let tables = match row(&score.rows, "tables") {
        Some(found) => found,
        None => return,
    };
    let charts = match row(&score.rows, "charts") {
        Some(found) => found,
        None => return,
    };
    assert!(after.count("tables") > 0, "structured export has native a:tbl");
    assert!(after.count("charts") > 0, "structured export has native chart");
    assert_eq!(tables.status, "kept", "table structure survives round trip");
    assert_eq!(charts.status, "kept", "chart structure survives round trip");
    let slide1 = match read_xml(&archive.files, "ppt/slides/slide1.xml") {
        Some(xml) => xml,
        None => {
            assert!(false, "slide1.xml present");
            return;
        }
    };
    assert!(slide1.contains("<a:tbl>"), "slide1 carries DrawingML table");
    let slide2 = match read_xml(&archive.files, "ppt/slides/slide2.xml") {
        Some(xml) => xml,
        None => {
            assert!(false, "slide2.xml present");
            return;
        }
    };
    assert!(slide2.contains("<c:chart"), "slide2 carries chart frame");
    let chart1 = match read_xml(&archive.files, "ppt/charts/chart1.xml") {
        Some(xml) => xml,
        None => {
            assert!(false, "chart1.xml present");
            return;
        }
    };
    assert!(chart1.contains("<c:v>"), "chart part caches c:v values");
    assert!(after.text.contains("Quarterly results"), "title survives");
    assert!(after.text.contains("North"), "table cell text survives");
    assert!(
        !after.text.contains(" | "),
        "no pipe-joined flattened fallback may appear"
    );
}

#[test]
fn flat_pptx_text_stays_flat_instead_of_faking_structure() {
    let fixtures = build_all();
    let vectors = vectors_for(&fixtures);
    let index = match fixtures
        .iter()
        .position(|fixture| fixture.id == "hb-pptx-table-chart")
    {
        Some(found) => found,
        None => {
            assert!(false, "hb-pptx-table-chart fixture present");
            return;
        }
    };
    let before = match vectors.get(index) {
        Some(vector) => vector,
        None => {
            assert!(false, "hb-pptx-table-chart vector present");
            return;
        }
    };
    let slides = [
        pptx_slide("Quarterly results", &before.text),
        pptx_slide("Margin trend", &before.text),
    ];
    let archive = match local_archive(&export_pptx(&slides).bytes) {
        Some(found) => found,
        None => return,
    };
    let after = match feature_vector("pptx", &archive) {
        Ok(vector) => vector,
        Err(error) => {
            assert!(false, "flat export vector: {error}");
            return;
        }
    };
    let score = score_vectors(before, &after, "pptx");
    let tables = match row(&score.rows, "tables") {
        Some(found) => found,
        None => return,
    };
    let charts = match row(&score.rows, "charts") {
        Some(found) => found,
        None => return,
    };
    assert_eq!(after.count("tables"), 0, "flat input not dressed as table");
    assert_eq!(after.count("charts"), 0, "flat input not dressed as chart");
    assert_eq!(tables.status, "dropped", "table loss is scored");
    assert_eq!(charts.status, "dropped", "chart loss is scored");
    assert!(after.text.contains("Quarterly results"), "flat text survives");
    assert!(score.overall < 1.0, "structure loss lowers overall score");
}

#[test]
fn shipped_make_zip_stored_writes_readable_multipart_xlsx() {
    let rows = vec![
        vec!["A".to_string(), "B".to_string()],
        vec!["1".to_string(), "2".to_string()],
    ];
    let bytes = build_xlsx(&rows).bytes;
    let archive = match read_stored_zip(&bytes, &ZipOptions::default()) {
        Ok(found) => found,
        Err(error) => {
            assert!(false, "central directory read failed: {error}");
            return;
        }
    };
    assert!(archive.entries > 1, "a workbook has several OOXML parts");
    assert_eq!(archive.names.len(), archive.entries, "every entry named");
    let ok = match archive.files.get("xl/workbook.xml") {
        Some(data) => !data.is_empty(),
        None => false,
    };
    assert!(ok, "workbook part readable at recorded local offset");
}

#[test]
fn office_helpers_sources_remain_exporters() {
    let xlsx = suite("js/modules-export/02_xlsx.js");
    assert!(xlsx.contains("function makeZipStored"));
    assert!(xlsx.contains("function buildXLSX"));
    let docs = suite("js/modules-export/04_docx_pptx_md.js");
    assert!(docs.contains("function exportPPTX"));
    assert!(docs.contains("function exportDOCX"));
    let preview = suite("drive/modules/08_preview_parse.js");
    assert!(preview.contains("function parseCsv"));
    let sanitize = suite("docs/docs-sanitize.js");
    assert!(sanitize.contains("typeof DOMParser === \"undefined\""));
}
