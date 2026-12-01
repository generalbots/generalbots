use super::*;

fn keys(list: &[&str]) -> Vec<String> {
    list.iter().map(|k| k.to_string()).collect()
}

#[test]
fn an_empty_folder_is_found_by_its_marker_in_the_parent_listing() {
    let parent = keys(&[
        "users/u1/notes.txt",
        "users/u1/qa-empty/",
        "users/u1/other/a.txt",
    ]);
    assert_eq!(
        classify("users/u1/qa-empty", Vec::new(), &parent),
        FolderTarget::EmptyMarker
    );
    assert_eq!(
        classify("users/u1/qa-empty/", Vec::new(), &parent),
        FolderTarget::EmptyMarker
    );
}

#[test]
fn a_folder_with_files_is_moved_child_by_child() {
    let children = keys(&["users/u1/docs/a.txt", "users/u1/docs/sub/b.txt"]);
    assert_eq!(
        classify("users/u1/docs", children.clone(), &[]),
        FolderTarget::Children(children)
    );
}

#[test]
fn a_path_that_does_not_exist_stays_missing() {
    let parent = keys(&[
        "users/u1/qa-empty2/",
        "users/u1/qa-empty.txt",
        "users/u1/x/qa-empty/",
    ]);
    assert_eq!(
        classify("users/u1/qa-empty", Vec::new(), &parent),
        FolderTarget::Missing
    );
    assert_eq!(
        classify("users/u1/qa-empty", Vec::new(), &[]),
        FolderTarget::Missing
    );
}

#[test]
fn the_parent_prefix_and_marker_are_read_from_the_key() {
    assert_eq!(parent_prefix("users/u1/qa-empty"), "users/u1/");
    assert_eq!(parent_prefix("users/u1/qa-empty/"), "users/u1/");
    assert_eq!(parent_prefix("top"), "");
    assert_eq!(folder_marker("users/u1/qa-empty"), "users/u1/qa-empty/");
    assert_eq!(folder_marker("users/u1/qa-empty/"), "users/u1/qa-empty/");
}

#[test]
fn only_an_empty_recorded_folder_restores_without_objects() {
    assert!(restores_as_empty_folder(true, 0, 0));
    assert!(
        !restores_as_empty_folder(false, 0, 0),
        "a failed listing keeps the entry"
    );
    assert!(
        !restores_as_empty_folder(true, 0, 42),
        "a folder that held files is not silently emptied"
    );
    assert!(!restores_as_empty_folder(true, 3, 0));
}
