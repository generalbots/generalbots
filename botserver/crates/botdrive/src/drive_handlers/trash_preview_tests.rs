use super::*;

#[test]
fn a_file_restores_onto_its_exact_original_key() {
    assert_eq!(
        preview_destination("users/u1/report.pdf", false),
        "users/u1/report.pdf"
    );
    assert_eq!(
        preview_destination("users/u1/report.pdf/", false),
        "users/u1/report.pdf"
    );
}

#[test]
fn a_folder_previews_its_original_prefix() {
    assert_eq!(
        preview_destination("users/u1/Projects", true),
        "users/u1/Projects/"
    );
    assert_eq!(
        preview_destination("users/u1/Projects/", true),
        "users/u1/Projects/"
    );
}

#[test]
fn the_dialog_name_is_the_last_path_segment() {
    assert_eq!(preview_name("users/u1/report.pdf"), "report.pdf");
    assert_eq!(preview_name("users/u1/Projects/"), "Projects");
    assert_eq!(preview_name("top.txt"), "top.txt");
}

#[test]
fn a_destination_never_loses_its_scope_prefix() {
    let path = "users/abc123/My Documents/notes.txt";
    assert_eq!(preview_destination(path, false), path);
    assert!(preview_destination(path, false).starts_with("users/"));
}
