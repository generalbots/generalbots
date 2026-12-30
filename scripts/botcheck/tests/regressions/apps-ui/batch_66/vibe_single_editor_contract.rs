use super::support::{check, read_rel, repo_root, require_absent, require_match};

#[test]
fn vibe_single_editor_contract() -> Result<(), String> {
    let root = repo_root();
    let partial = read_rel(&root, "botui/ui/suite/partials/vibe.html")?;
    let toolbar = read_rel(&root, "botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js")?;
    let dialogs = read_rel(&root, "botui/ui/suite/vibe/vibe-dialogs.js")?;
    let run_context = read_rel(&root, "botui/ui/suite/vibe/vibe-run-context.js")?;
    let db_register =
        read_rel(&root, "botui/ui/suite/vibe/dialog-db/99_register.js")?;

    require_absent(
        &partial,
        r"dialog-code/",
        "the Vibe entry loads no dialog-code module",
    )?;
    require_absent(
        &partial,
        r"vibe-code-editor|vibeCodeFileList|vibeMonacoHost",
        "the Vibe entry ships no parallel code-editor host",
    )?;
    require_match(
        &toolbar,
        r#"openSharedApp\("editor""#,
        "the visible Editor command opens the shared Editor",
    )?;
    require_match(
        &db_register,
        r#"register\("db""#,
        "the dialog host still registers the retained Database dialog",
    )?;
    require_absent(
        &dialogs,
        r#"register\(\s*"code""#,
        "the dialog host does not register a code dialog",
    )?;
    require_match(
        &run_context,
        r"code && code\.state && code\.state\.current",
        "the run-context reader guards the retired code dialog state",
    )?;
    check(true, "all six vibe single-editor checks completed")
}
