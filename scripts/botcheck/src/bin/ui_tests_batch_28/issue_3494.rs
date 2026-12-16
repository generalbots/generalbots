use super::util::{has_no_alert, read};
use regex::Regex;

fn is_folder(folders: &[&str], path: &str) -> bool {
    folders.iter().any(|entry| *entry == path)
}

fn move_check_descendants(folders: &[&str], paths: &[&str], dest: &str) -> Option<String> {
    for path in paths {
        if is_folder(folders, path) && (dest == *path || dest.starts_with(&format!("{path}/"))) {
            return Some((*path).to_string());
        }
    }
    None
}

#[test]
fn issue_3494_drive_move_and_chat_handoff() {
    let html = read("botui/ui/suite/drive/drive.html");
    let mov = read("botui/ui/suite/drive/modules/13_move.js");
    let assist = read("botui/ui/suite/drive/ask-assistant.js");
    let css = read("botui/ui/suite/drive/drive.css");

    assert!(mov.contains("row.setAttribute(\"draggable\", \"true\")")
        && mov.contains("application/x-gb-drive-paths"));
    assert!(mov.contains("data-type=\"folder\"][data-path") && mov.contains("move-drop-target"));
    assert!(mov.contains("DriveMove.springTimer = setTimeout")
        && mov.contains("loadFiles(folder.dataset.path"));
    assert!(mov.contains("function openMovePicker(paths)") && mov.contains("moveFolderOptions()"));
    assert!(mov.contains("moveFolderOptions()")
        && mov.contains("function moveSelectedPaths()"));

    assert!(mov.contains("drive-move-selected")
        || mov.contains("\"{count} item(s) selected\""));
    assert!(mov.contains("drive-move-destination") && mov.contains("Destination folder"));
    assert!((mov.contains("function moveConflictNames") && mov.contains("move-destination-preview"))
        || mov.contains("drive-move-preview"));
    assert!(mov.contains("stage.conflicts.length") && mov.contains("move-conflicts"));
    assert!(mov.contains("Conflicts could not be checked"));
    assert!(mov.contains("destPaths") && mov.contains("same-folder"));

    assert!(mov.contains("function moveCheckDescendants")
        && mov.contains("drive-move-descendant"));
    assert!(mov.contains("dragleave") && mov.contains("folder.dataset.moveOver = \"\""));
    assert!(mov.contains("event.dataTransfer.types.includes")
        && mov.contains("event.preventDefault()"));

    assert!(mov.contains("drive-move-partial")
        && mov.contains("Moved {moved} item(s); {failed} failed."));
    assert!(mov.contains("DriveMove.history.push({ at: Date.now(), moves: results.moved })"));
    assert!(mov.contains("function undoLastMove") && mov.contains("drive-move-undo"));
    assert!(mov.contains("DriveMove.history.length > 20")
        && mov.contains("DriveMove.history.shift()"));
    assert!(mov.contains("drive-move-undo-partial") && mov.contains("drive-move-undone"));
    let storage_re = Regex::new(r"localStorage|sessionStorage");
    let no_stale_storage = storage_re
        .map(|re| !re.is_match(&mov))
        .unwrap_or(false);
    assert!(no_stale_storage && mov.contains("var DriveMove = {"));

    assert!(html.contains("/suite/js/entity-chat-app.js")
        && html.contains("/suite/css/entity-chat-app.css"));
    assert!(assist.contains("window.GBAppAssist.mount") && assist.contains("app: \"drive\""));
    assert!(assist.contains("function selectedNames()")
        && assist.contains(".split(\"/\").filter(Boolean).pop()"));
    assert!(assist.contains("How should I organize this selection?"));
    let secret_re = Regex::new(
        r"(?i)getSignedUrl|signed|https?://|body:|file\.content",
    );
    assert!(secret_re.map(|re| !re.is_match(&assist)).unwrap_or(false));
    assert!(assist.contains("function recheck()") && assist.contains("return names.every"));
    let send_re = Regex::new(r"sendMessage\s*\(|\.send\s*\(|requestSubmit\s*\(");
    assert!(send_re.map(|re| !re.is_match(&assist)).unwrap_or(false));
    assert!(assist.contains("optIn: false"));

    assert!(has_no_alert(&format!("{mov}{assist}")));
    assert!(mov.contains("onclick=") || mov.contains("button.addEventListener(\"click\""));
    assert!(html.contains("id=\"drive-ask-assistant\"")
        && html.contains("aria-label=\"Ask assistant\""));
    assert!(Regex::new("@media").map(|re| re.is_match(&css)).unwrap_or(false)
        || html.contains("@media"));

    let folders = ["/a", "/a/b"];
    assert_eq!(
        move_check_descendants(&folders, &["/a"], "/a/b"),
        Some("/a".to_string())
    );
    assert_eq!(move_check_descendants(&folders, &["/a"], "/other"), None);
    assert_eq!(move_check_descendants(&folders, &["/a/b"], "/a"), None);
}
