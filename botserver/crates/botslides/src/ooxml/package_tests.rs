//! Package surgery contract: untouched entries keep their bytes, edits replace
//! one entry, and add/remove change only the entry list (#3268).

use std::io::{Cursor, Read, Write};

use super::package::{
    part_names, read_part_bytes, read_part_text, rewrite_package, rewrite_package_editing,
    PackageEdits,
};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive};

fn package(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, content) in entries {
            zip.start_file(*name, options).expect("entry");
            zip.write_all(content.as_bytes()).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut content = String::new();
    archive
        .by_name(name)
        .expect("part")
        .read_to_string(&mut content)
        .expect("read");
    content
}

#[test]
fn untouched_entries_are_copied_byte_for_byte() {
    let original = package(&[
        ("ppt/presentation.xml", "<p:presentation/>"),
        ("ppt/slides/slide1.xml", "<p:sld/>"),
        ("ppt/theme/theme1.xml", "<a:theme/>"),
    ]);
    let output = rewrite_package(&original, &["ppt/slides/slide1.xml".to_string()], |_, _| {
        Ok(Some(b"<p:sld patched=\"1\"/>".to_vec()))
    })
    .expect("rewrite");

    assert_eq!(part(&output, "ppt/slides/slide1.xml"), "<p:sld patched=\"1\"/>");
    assert_eq!(part(&output, "ppt/presentation.xml"), "<p:presentation/>");
    assert_eq!(part(&output, "ppt/theme/theme1.xml"), "<a:theme/>");
    assert_eq!(part_names(&output).expect("names").len(), 3);
}

#[test]
fn adding_and_removing_entries_leaves_the_rest_untouched() {
    let original = package(&[
        ("ppt/presentation.xml", "<p:presentation/>"),
        ("ppt/slides/slide1.xml", "<p:sld>keep</p:sld>"),
        ("ppt/slides/slide2.xml", "<p:sld>gone</p:sld>"),
    ]);
    let mut edits = PackageEdits::new();
    edits.remove("ppt/slides/slide2.xml");
    edits.add("ppt/slides/slide3.xml", b"<p:sld>new</p:sld>".to_vec());
    let output = rewrite_package_editing(&original, &edits).expect("edits");

    assert_eq!(part(&output, "ppt/slides/slide1.xml"), "<p:sld>keep</p:sld>");
    assert_eq!(part(&output, "ppt/slides/slide3.xml"), "<p:sld>new</p:sld>");
    let names = part_names(&output).expect("names");
    assert!(!names.iter().any(|name| name == "ppt/slides/slide2.xml"));
    assert_eq!(names.len(), 3);
}

#[test]
fn reading_a_missing_part_is_not_an_error() {
    let original = package(&[("ppt/presentation.xml", "<p:presentation/>")]);
    assert_eq!(read_part_bytes(&original, "ppt/slides/slide9.xml").expect("read"), None);
    assert_eq!(read_part_text(&original, "ppt/presentation.xml").expect("read"), Some("<p:presentation/>".to_string()));
}

#[test]
fn an_empty_edit_list_returns_the_same_entries() {
    let original = package(&[("ppt/presentation.xml", "<p:presentation/>")]);
    let output = rewrite_package_editing(&original, &PackageEdits::new()).expect("edits");
    assert_eq!(part_names(&output).expect("names"), part_names(&original).expect("names"));
    assert_eq!(part(&output, "ppt/presentation.xml"), "<p:presentation/>");
    // The shared rewriter hands back the very same file when nothing is edited
    // (#3266); the slides-local copy used to rebuild the container.
    assert_eq!(output, original, "an empty edit list must not touch the container");
}
