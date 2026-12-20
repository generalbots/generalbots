//! ZIP manipulation shared by the slide order and slide identity tests.

use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub fn read_parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("open zip package");
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("zip entry");
        let name = match file.name() {
            Ok(name) => name.to_string(),
            Err(error) => panic!("zip entry name: {error}"),
        };
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read zip entry");
        entries.push((name, content));
    }
    entries
}

pub fn write_parts(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for (name, content) in entries {
            zip.start_file(name.as_str(), options).expect("start zip entry");
            zip.write_all(content).expect("write zip entry");
        }
        zip.finish().expect("finish zip package");
    }
    cursor.into_inner()
}

pub fn rewrite_parts(
    bytes: &[u8],
    change: impl FnOnce(&mut Vec<(String, Vec<u8>)>),
) -> Vec<u8> {
    let mut entries = read_parts(bytes);
    change(&mut entries);
    write_parts(&entries)
}

pub fn replace_part(
    bytes: &[u8],
    name: &str,
    mut transform: impl FnMut(&str) -> String,
) -> Vec<u8> {
    let mut found = false;
    let out = rewrite_parts(bytes, |entries| {
        for (entry_name, content) in entries.iter_mut() {
            if entry_name.as_str() != name {
                continue;
            }
            let text = String::from_utf8_lossy(content.as_slice()).into_owned();
            *content = transform(&text).into_bytes();
            found = true;
        }
    });
    assert!(found, "package has no part {name}");
    out
}

pub fn remove_part(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut removed = false;
    let out = rewrite_parts(bytes, |entries| {
        let before = entries.len();
        entries.retain(|(entry_name, _)| entry_name.as_str() != name);
        removed = before != entries.len();
    });
    assert!(removed, "package has no part {name}");
    out
}

pub fn part_bytes(bytes: &[u8], name: &str) -> Vec<u8> {
    read_parts(bytes)
        .into_iter()
        .find(|(entry_name, _)| entry_name.as_str() == name)
        .map(|(_, content)| content)
        .unwrap_or_else(|| panic!("package has no part {name}"))
}

pub fn part_text(bytes: &[u8], name: &str) -> String {
    let raw = part_bytes(bytes, name);
    String::from_utf8_lossy(&raw).into_owned()
}

pub fn changed_parts(before: &[u8], after: &[u8]) -> Vec<String> {
    let before = read_parts(before);
    let after = read_parts(after);
    let mut changed = Vec::new();
    for (name, content) in &before {
        let still_same = after
            .iter()
            .find(|(entry_name, _)| entry_name.as_str() == name.as_str())
            .is_some_and(|(_, next)| next == content);
        if !still_same {
            changed.push(name.clone());
        }
    }
    for (name, _) in &after {
        if !before
            .iter()
            .any(|(entry_name, _)| entry_name.as_str() == name.as_str())
        {
            changed.push(name.clone());
        }
    }
    changed.sort();
    changed
}
