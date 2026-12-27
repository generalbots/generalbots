//! `publish::tests` — split per #1443.

use super::*;

fn test_project(name: &str) -> Project {
    let now = chrono::Utc::now();
    Project {
        id: Uuid::new_v4(),
        org_id: Uuid::nil(),
        branch_id: Uuid::nil(),
        name: name.to_string(),
        project_type: "app-htmx".to_string(),
        repository: String::new(),
        framework: None,
        custom_domain: None,
        source_control: "native".to_string(),
        status: "active".to_string(),
        environment: "development".to_string(),
        payload: Value::Null,
        limits: serde_json::json!({}),
        created_at: now,
        updated_at: now,
    }
}

#[tokio::test]
async fn collect_workspace_files_packages_source_and_skips_vcs() {
    let _guard = harness::WORKSPACE_ENV_LOCK.lock().await;
    let tmp = std::env::temp_dir().join(format!("vibe-publish-test-{}", Uuid::new_v4()));
    let previous = harness::set_workspace_root(&tmp);
    let project = test_project("My Web App");
    let slug = VmLifecycle::alm_repo(&project.name);
    let dir = harness::workspace_root().join(&slug);
    std::fs::create_dir_all(dir.join("src")).expect("mkdir src");
    std::fs::create_dir_all(dir.join(".git")).expect("mkdir .git");
    std::fs::write(dir.join("README.md"), b"# demo").expect("write README");
    std::fs::write(dir.join("src/main.rs"), b"fn main() {}").expect("write main");
    std::fs::write(dir.join(".git/config"), b"[core]").expect("write git config");

    let files = collect_workspace_files(&project).expect("collect files");
    let paths: Vec<String> = files
        .iter()
        .map(|f| f["path"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(paths.contains(&"README.md".to_string()), "paths: {paths:?}");
    assert!(
        paths.contains(&"src/main.rs".to_string()),
        "paths: {paths:?}"
    );
    assert!(
        !paths.iter().any(|p| p.starts_with(".git")),
        "VCS dirs must be excluded: {paths:?}"
    );
    let main = files
        .iter()
        .find(|f| f["path"] == "src/main.rs")
        .expect("main.rs");
    let content: Vec<u8> = serde_json::from_value(main["content"].clone()).expect("content bytes");
    assert_eq!(content, b"fn main() {}");

    let _ = std::fs::remove_dir_all(&tmp);
    harness::restore_workspace_root(previous);
}

#[cfg(unix)]
#[tokio::test]
async fn collect_workspace_files_never_follows_a_symlink_out_of_the_project() {
    let _guard = harness::WORKSPACE_ENV_LOCK.lock().await;
    let tmp = std::env::temp_dir().join(format!("vibe-publish-link-{}", Uuid::new_v4()));
    let previous = harness::set_workspace_root(&tmp);
    let project = test_project("Linked App");
    let slug = VmLifecycle::alm_repo(&project.name);
    let dir = harness::workspace_root().join(&slug);
    std::fs::create_dir_all(&dir).expect("mkdir project");
    std::fs::write(dir.join("README.md"), b"# demo").expect("write README");

    let outside = std::env::temp_dir().join(format!("vibe-publish-out-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&outside).expect("mkdir outside");
    std::fs::write(outside.join("secret.txt"), b"host secret").expect("write secret");
    std::os::unix::fs::symlink(&outside, dir.join("leak")).expect("create symlink");

    let files = collect_workspace_files(&project).expect("collect files");
    let paths: Vec<String> = files
        .iter()
        .map(|f| f["path"].as_str().unwrap_or("").to_string())
        .collect();
    assert!(
        !paths.iter().any(|p| p.starts_with("leak")),
        "a symlink must not be packaged: {paths:?}"
    );

    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&outside);
    harness::restore_workspace_root(previous);
}

#[tokio::test]
async fn collect_workspace_files_applies_publish_root_to_native_workspace() {
    let _guard = harness::WORKSPACE_ENV_LOCK.lock().await;
    let tmp = std::env::temp_dir().join(format!("vibe-publish-root-{}", Uuid::new_v4()));
    let previous = harness::set_workspace_root(&tmp);
    let mut project = test_project("Rooted Native Site");
    project.payload = serde_json::json!({ "publish_root": "site" });
    let slug = VmLifecycle::project_slug(&project.name);
    let dir = harness::workspace_root().join(&slug);
    std::fs::create_dir_all(dir.join("site/apps")).expect("mkdir site/apps");
    std::fs::write(dir.join("README.md"), b"# outside root").expect("write README");
    std::fs::write(dir.join("site/index.html"), b"<h1>home</h1>").expect("write index");
    std::fs::write(dir.join("site/apps/app.js"), b"console.log('ok')").expect("write app");

    let files = collect_workspace_files(&project).expect("collect rooted files");
    let mut paths: Vec<String> = files
        .iter()
        .map(|f| f["path"].as_str().unwrap_or("").to_string())
        .collect();
    paths.sort();
    assert_eq!(paths, vec!["apps/app.js".to_string(), "index.html".to_string()]);
    let index = files
        .iter()
        .find(|f| f["path"] == "index.html")
        .expect("index.html at payload root");
    let content: Vec<u8> = serde_json::from_value(index["content"].clone()).expect("content bytes");
    assert_eq!(content, b"<h1>home</h1>");

    let _ = std::fs::remove_dir_all(&tmp);
    harness::restore_workspace_root(previous);
}

#[cfg(unix)]
#[tokio::test]
async fn collect_workspace_files_rejects_symlink_named_like_excluded_dir_under_publish_root() {
    let _guard = harness::WORKSPACE_ENV_LOCK.lock().await;
    let tmp = std::env::temp_dir().join(format!("vibe-publish-root-link-{}", Uuid::new_v4()));
    let previous = harness::set_workspace_root(&tmp);
    let mut project = test_project("Linked Rooted Site");
    project.payload = serde_json::json!({ "publish_root": "site" });
    let slug = VmLifecycle::project_slug(&project.name);
    let dir = harness::workspace_root().join(&slug);
    std::fs::create_dir_all(dir.join("site")).expect("mkdir site");
    std::fs::write(dir.join("site/index.html"), b"<h1>home</h1>").expect("write index");
    let outside = std::env::temp_dir().join(format!("vibe-publish-root-out-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&outside).expect("mkdir outside");
    std::fs::write(outside.join("secret.txt"), b"host secret").expect("write secret");
    std::os::unix::fs::symlink(&outside, dir.join("site/dist")).expect("create symlink");

    let err = collect_workspace_files(&project)
        .expect_err("symlink inside publish root must be rejected");
    assert!(
        err.contains("publish_root 'site' contains a symlink entry: site/dist"),
        "unexpected error: {err}"
    );

    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&outside);
    harness::restore_workspace_root(previous);
}

#[tokio::test]
async fn website_run_probe_ignores_dirty_git_backed_worktree() {
    let _guard = harness::WORKSPACE_ENV_LOCK.lock().await;
    let tmp = std::env::temp_dir().join(format!("vibe-probe-git-{}", Uuid::new_v4()));
    let previous = harness::set_workspace_root(&tmp);
    let mut project = test_project("Dirty Imported Site");
    project.project_type = "website".to_string();
    project.payload = serde_json::json!({ "publish_root": "site" });
    let slug = VmLifecycle::project_slug(&project.name);
    let dir = harness::workspace_root().join(&slug);
    std::fs::create_dir_all(dir.join(".git")).expect("mkdir .git");
    std::fs::write(dir.join("index.html"), b"dirty").expect("write dirty file");

    // A missing/uncommitted publish_root in the worktree must not block Run:
    // git-backed deploys materialize committed HEAD in deploy_source.
    for mode in ["git", "github", "import"] {
        project.source_control = mode.to_string();
        let files = probe_workspace_files(&project)
            .unwrap_or_else(|e| panic!("{mode} probe must ignore dirty worktree: {e}"));
        assert!(files.is_empty(), "{mode}: git-backed probe returns no seed marker");
    }

    // Native websites still use the workspace probe (and report missing root).
    project.source_control = "native".to_string();
    let err = probe_workspace_files(&project)
        .expect_err("native probe still validates the workspace publish_root");
    assert!(err.contains("publish_root 'site'"), "unexpected error: {err}");

    let _ = std::fs::remove_dir_all(&tmp);
    harness::restore_workspace_root(previous);
}
