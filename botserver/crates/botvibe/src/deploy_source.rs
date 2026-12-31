//! Reform #1505 — git-revision deploy source for website payloads.
//!
//! A deploy must ship **committed state**, not whatever happens to sit in the
//! agent workspace. Git-backed projects (`git`, external `github` clones and
//! `import`ed checkouts) have the payload materialized with `git archive` from
//! the checkout HEAD (the same revision the deploy pipeline snapshotted into
//! `release/deploy-<ts>`), so PROD is always byte-identical to the pushed
//! commit and a rollback re-materializes from history instead of live
//! workspace state.
//!
//! Native-mode projects (no checkout) keep the legacy workspace walk.

use crate::harness::cmd::run;
use crate::projects::Project;
use crate::publish::{
    check_payload_budget, format_payload_diagnostics, site_workspace_budget, BudgetViolation,
    PayloadFile, PayloadFileMeta,
};
use serde_json::Value;

/// Source-control modes whose workspace is a real git checkout and therefore
/// deploys committed state (#1505). `github` clones the caller's repository
/// and `import` clones then pushes it into internal ALM, but both keep their
/// original `source_control` value — deploy must treat them like `git` (#4516).
pub fn is_git_backed(source_control: &str) -> bool {
    matches!(source_control, "git" | "github" | "import")
}

/// Key in a project's payload holding the optional publish root directory.
pub const PUBLISH_ROOT_KEY: &str = "publish_root";

/// Validate an optional publish root: a relative POSIX directory path inside
/// the workspace/repository (e.g. `site`). An empty value means the repository
/// root. Absolute paths, traversal segments, backslashes and control bytes are
/// rejected so stripping can never escape the checkout.
pub fn validate_publish_root(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > 255 {
        return Err("publish_root must be at most 255 characters".to_string());
    }
    if trimmed.contains('\0') || trimmed.contains('\\') {
        return Err("publish_root must be a relative POSIX path".to_string());
    }
    if trimmed.starts_with('/') || has_windows_drive_prefix(trimmed) {
        return Err("publish_root must be a relative path".to_string());
    }
    let mut parts = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(format!(
                "publish_root '{raw}' contains an invalid path segment"
            ));
        }
        if part.chars().any(char::is_control) {
            return Err(format!(
                "publish_root '{raw}' contains an invalid character"
            ));
        }
        parts.push(part);
    }
    Ok(parts.join("/"))
}

fn has_windows_drive_prefix(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

/// Read and validate `payload.publish_root` from a project.
pub fn project_publish_root(project: &Project) -> Result<Option<String>, String> {
    let Some(value) = project.payload.get(PUBLISH_ROOT_KEY) else {
        return Ok(None);
    };
    match value {
        Value::Null => Ok(None),
        Value::String(raw) => {
            let normalized = validate_publish_root(raw)?;
            if normalized.is_empty() {
                Ok(None)
            } else {
                Ok(Some(normalized))
            }
        }
        _ => Err("publish_root must be a relative path string".to_string()),
    }
}

/// Strip `publish_root` from a relative payload path. `Ok(None)` means the
/// path is valid but lies outside the selected root (so it is not shipped).
/// Invalid paths (absolute, traversal, NUL, backslash or empty components) are
/// rejected.
pub fn strip_publish_root(
    path: &str,
    publish_root: Option<&str>,
) -> Result<Option<String>, String> {
    if path.is_empty()
        || path.contains('\0')
        || path.contains('\\')
        || path.starts_with('/')
        || has_windows_drive_prefix(path)
    {
        return Err(format!("invalid publish path '{path}'"));
    }
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(format!("invalid publish path '{path}'"));
        }
    }
    match publish_root {
        None => Ok(Some(path.to_string())),
        Some(root) => {
            if path == root {
                return Ok(None);
            }
            let prefix = format!("{root}/");
            match path.strip_prefix(&prefix) {
                Some(rest) if !rest.is_empty() => Ok(Some(rest.to_string())),
                _ => Ok(None),
            }
        }
    }
}

/// Run a `git` command inside `cwd`, returning trimmed stdout. Any failure
/// (binary missing, non-zero exit, timeout) collapses into a descriptive
/// `String` — callers decide whether to fall back or fail the deploy.
fn git_run(cwd: &std::path::Path, args: &[&str]) -> Result<String, String> {
    let owned: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    let out = run("git", &owned, cwd, 60).map_err(|e| format!("git {args:?}: {e}"))?;
    if out.exit_code != Some(0) {
        return Err(format!("git {args:?}: {}", out.stderr.trim()));
    }
    Ok(out.stdout.trim().to_string())
}

/// The workspace checkout of `project`, if it is a real git-backed clone.
fn git_checkout(project: &Project) -> Result<std::path::PathBuf, String> {
    if !is_git_backed(&project.source_control) {
        return Err(format!("project '{}' is not git-controlled", project.name));
    }
    let safe = crate::vm_lifecycle::VmLifecycle::project_slug(&project.name);
    let cwd = crate::harness::ensure_workspace(&safe)?;
    if !cwd.join(".git").exists() {
        return Err(format!(
            "workspace '{}' has no git checkout yet — provisioning pending",
            cwd.display()
        ));
    }
    Ok(cwd)
}

/// Resolve the revision to deploy: an explicit `rev` when given, otherwise
/// the checkout HEAD. An empty/unborn HEAD (fresh repo, nothing committed)
/// is reported as `None`; git-backed deploys reject it rather than shipping
/// uncommitted workspace files.
pub fn deploy_revision(project: &Project, rev: Option<&str>) -> Result<Option<String>, String> {
    let cwd = git_checkout(project)?;
    match rev {
        Some(r) if !r.trim().is_empty() => resolve_git_commit(&cwd, r.trim()).map(Some),
        _ => {
            let head = git_run(&cwd, &["rev-parse", "HEAD"]).unwrap_or_else(|e| {
                log::warn!("git rev-parse HEAD failed: {e}");
                String::new()
            });
            if head.is_empty() {
                Ok(None)
            } else {
                Ok(Some(head))
            }
        }
    }
}

/// Resolve an explicit revision as a commit object before using it as a
/// `git archive` argument. `--end-of-options` prevents a caller-supplied
/// revision beginning with `-` from being interpreted as a Git option.
fn resolve_git_commit(cwd: &std::path::Path, revision: &str) -> Result<String, String> {
    let commitish = format!("{revision}^{{commit}}");
    git_run(
        cwd,
        &["rev-parse", "--verify", "--end-of-options", &commitish],
    )
}

fn deploy_budget_error(violation: &BudgetViolation, metas: &[PayloadFileMeta]) -> String {
    let diagnostics = format_payload_diagnostics(metas);
    match violation {
        BudgetViolation::TooManyFiles { count, limit } => format!(
            "deploy payload has {count} files; the limit is {limit}; {diagnostics}"
        ),
        BudgetViolation::FileTooLarge {
            path,
            bytes,
            limit,
        } => format!(
            "deploy payload file '{path}' is {bytes} bytes; the per-file limit is {limit}; {diagnostics}"
        ),
        BudgetViolation::TotalTooLarge { limit, .. } => {
            format!("deploy payload exceeds size budget ({limit} bytes); {diagnostics}")
        }
    }
}

fn archive_entry_rel<R: std::io::Read>(
    entry: &tar::Entry<'_, R>,
    publish_root: Option<&str>,
    project_name: &str,
) -> Result<Option<String>, String> {
    let path = match entry.path() {
        Ok(path) => path.to_string_lossy().replace('\\', "/"),
        Err(_) => return Ok(None),
    };
    let entry_type = entry.header().entry_type();
    if let Some(root) = publish_root {
        let under_root = path == root || path.starts_with(&format!("{root}/"));
        // A symlink/hardlink at or inside the publish root could escape the
        // checkout when extracted — reject the deploy instead of shipping it.
        if under_root && (entry_type.is_symlink() || entry_type.is_hard_link()) {
            return Err(format!(
                "publish_root '{root}' contains a symlink entry: {path}"
            ));
        }
    }
    // git archive output is trusted (no `..`, no absolute paths), but the
    // guard stays — the payload shape is shared with user-facing staging.
    // Reject hostile traversal/absolute/backslash paths instead of silently
    // dropping them so a malformed archive cannot partially deploy.
    // Git emits directory headers such as ".github/" and "site/apps/".
    // Remove exactly the directory marker, keeping all path checks intact
    // for empty components, traversal, links and ordinary file entries.
    let candidate = if entry_type.is_dir() {
        path.strip_suffix('/').unwrap_or(&path)
    } else {
        &path
    };
    let rel = match strip_publish_root(candidate, publish_root) {
        Ok(Some(rel)) => rel,
        Ok(None) => return Ok(None),
        Err(e) => {
            return Err(format!(
                "Vibe deploy-source {project_name}: invalid archive path '{path}': {e}"
            ));
        }
    };
    if !entry_type.is_file() {
        return Ok(None);
    }
    Ok(Some(rel))
}

fn read_archive_metadata(
    path: &std::path::Path,
    publish_root: Option<&str>,
    project_name: &str,
) -> Result<Vec<PayloadFileMeta>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open deploy archive: {e}"))?;
    let mut archive = tar::Archive::new(std::io::BufReader::new(file));
    let mut metas = Vec::new();
    for entry in archive.entries().map_err(|e| format!("tar: {e}"))? {
        let entry = entry.map_err(|e| format!("tar entry: {e}"))?;
        let Some(rel) = archive_entry_rel(&entry, publish_root, project_name)? else {
            continue;
        };
        let bytes = entry
            .header()
            .size()
            .map_err(|e| format!("tar size {rel}: {e}"))?;
        metas.push(PayloadFileMeta { path: rel, bytes });
    }
    Ok(metas)
}

fn read_archive_contents(
    path: &std::path::Path,
    publish_root: Option<&str>,
    project_name: &str,
) -> Result<Vec<PayloadFile>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("open deploy archive: {e}"))?;
    let mut archive = tar::Archive::new(std::io::BufReader::new(file));
    let mut out = Vec::new();
    for entry in archive.entries().map_err(|e| format!("tar: {e}"))? {
        let mut entry = entry.map_err(|e| format!("tar entry: {e}"))?;
        let Some(rel) = archive_entry_rel(&entry, publish_root, project_name)? else {
            continue;
        };
        let mut content = Vec::new();
        std::io::Read::read_to_end(&mut entry, &mut content)
            .map_err(|e| format!("read {rel}: {e}"))?;
        out.push(PayloadFile {
            path: rel,
            content,
        });
    }
    Ok(out)
}

fn materialize_git_archive(
    cwd: &std::path::Path,
    revision: &str,
    project: &Project,
    publish_root: Option<&str>,
) -> Result<Vec<PayloadFile>, String> {
    let archive_path = std::env::temp_dir().join(format!(
        "vibe-deploy-{}.tar",
        uuid::Uuid::new_v4()
    ));
    let result = (|| -> Result<Vec<PayloadFile>, String> {
        // Write git's archive straight to a private temp file. Piping it
        // through the bounded command runner truncated stdout at 512 KiB and
        // lossy-decoded binary bytes; both broke real sites with media assets.
        let output_arg = format!("--output={}", archive_path.to_string_lossy());
        let args = vec![
            "archive".to_string(),
            "--format=tar".to_string(),
            output_arg,
            revision.to_string(),
        ];
        let out = run("git", &args, cwd, 180).map_err(|e| format!("git archive: {e}"))?;
        if out.exit_code != Some(0) {
            return Err(format!("git archive: {}", out.stderr.trim()));
        }
        let metas = read_archive_metadata(&archive_path, publish_root, &project.name)?;
        if metas.is_empty() {
            return Ok(Vec::new());
        }
        let budget = site_workspace_budget();
        if let Err(violation) = check_payload_budget(&metas, budget) {
            return Err(deploy_budget_error(&violation, &metas));
        }
        read_archive_contents(&archive_path, publish_root, &project.name)
    })();
    if archive_path.exists() {
        if let Err(e) = std::fs::remove_file(&archive_path) {
            log::warn!("Vibe deploy-source: remove temporary archive failed: {e}");
        }
    }
    result
}

/// Materialize the deploy payload for `project` from git revision `rev`
/// (HEAD when `None`). Every tracked file becomes a `{path, content}` entry —
/// the same shape `collect_workspace_files` produces, so the proxy staging
/// path (tar, limits, serveability checks) is unchanged.
///
/// Files come from `git archive`, i.e. the committed tree: uncommitted
/// workspace edits never leak into a deploy.
pub fn materialize_files(project: &Project, rev: Option<&str>) -> Result<Vec<PayloadFile>, String> {
    let publish_root = project_publish_root(project)?;
    // Native-mode projects (not git-backed) keep the legacy workspace walk —
    // the module contract. Git-backed projects (`git`, `github`, `import`)
    // never fall back here: a pending provisioning or git failure must fail
    // the deploy rather than ship uncommitted workspace state (#1505/#4516).
    if !is_git_backed(&project.source_control) {
        return fallback_files(project, "native mode");
    }
    let revision = deploy_revision(project, rev)?.ok_or_else(|| {
        format!(
            "project '{}' has no commits to deploy — commit before deploying",
            project.name
        )
    })?;
    let cwd = git_checkout(project)?;
    // The archive argv is shared by the surface/tests; the helper adds the
    // `--output=<private temp file>` flag so large binary archives do not go
    // through the bounded stdout command runner.
    let archive_argv: [&str; 3] = ["archive", "--format=tar", &revision];
    if archive_argv.iter().any(|arg| arg.is_empty()) {
        return Err("git archive command has an empty argument".to_string());
    }
    let files = materialize_git_archive(&cwd, &revision, project, publish_root.as_deref())?;
    if files.is_empty() {
        if let Some(root) = publish_root.as_deref() {
            return Err(format!(
                "publish_root '{root}' has no files in revision {}",
                botlib::text::truncate_at_char_boundary(&revision, 12)
            ));
        }
        return Err(format!(
            "project '{}' has an empty committed tree at revision {} — nothing to deploy",
            project.name,
            botlib::text::truncate_at_char_boundary(&revision, 12)
        ));
    }
    log::info!(
        "Vibe deploy-source {}: {} file(s) materialized from revision {}",
        project.name,
        files.len(),
        botlib::text::truncate_at_char_boundary(&revision, 12)
    );
    Ok(files)
}

/// Legacy source: the agent workspace walk. Used only by native-mode projects
/// (legacy rows with no git checkout). Git-backed projects never fall back —
/// uncommitted workspace edits must not be shipped (#1505/#4516).
fn fallback_files(project: &Project, reason: &str) -> Result<Vec<PayloadFile>, String> {
    log::info!(
        "Vibe deploy-source {}: using workspace files ({reason})",
        project.name
    );
    crate::publish::collect_workspace_payload(project, site_workspace_budget())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_project(name: &str, source_control: &str) -> Project {
        Project {
            id: uuid::Uuid::new_v4(),
            org_id: uuid::Uuid::new_v4(),
            branch_id: uuid::Uuid::new_v4(),
            name: name.to_string(),
            project_type: "website".to_string(),
            repository: String::new(),
            framework: None,
            custom_domain: None,
            source_control: source_control.to_string(),
            status: "active".to_string(),
            environment: "development".to_string(),
            payload: serde_json::json!({}),
            limits: serde_json::json!({}),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }
    }

    fn run_git(dir: &std::path::Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("spawn git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn git_backed_classification_includes_import_and_github() {
        for mode in ["git", "github", "import"] {
            assert!(is_git_backed(mode), "{mode} must be git-backed");
        }
        for mode in ["native", "", "other"] {
            assert!(!is_git_backed(mode), "{mode} must not be git-backed");
        }
    }

    #[test]
    fn deploy_revision_requires_git_mode() {
        let p = test_project("Native Site", "native");
        assert!(deploy_revision(&p, None).is_err());
    }

    #[test]
    fn explicit_revision_resolves_to_commit_and_cannot_be_a_git_option() {
        let base =
            std::env::temp_dir().join(format!("vibe-deploy-revision-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).expect("create temp repo");
        run_git(&base, &["init", "-b", "main"]);
        std::fs::write(base.join("index.html"), "committed-head").expect("write committed file");
        run_git(&base, &["add", "-A"]);
        run_git(
            &base,
            &[
                "-c",
                "user.name=Vibe Test",
                "-c",
                "user.email=vibe@test.local",
                "commit",
                "-m",
                "initial",
            ],
        );

        let expected = git_run(&base, &["rev-parse", "HEAD"]).expect("resolve HEAD");
        assert_eq!(
            resolve_git_commit(&base, "HEAD").expect("explicit HEAD"),
            expected
        );
        assert!(resolve_git_commit(&base, "--remote=ssh://example.invalid/repo").is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn publish_root_validation_rejects_traversal_and_absolute_paths() {
        assert_eq!(
            validate_publish_root("  site  ").expect("trimmed root"),
            "site"
        );
        assert_eq!(
            validate_publish_root("apps/site").expect("nested root"),
            "apps/site"
        );
        assert_eq!(validate_publish_root("   ").expect("empty root"), "");
        for hostile in [
            "/site",
            "C:/site",
            "c:site",
            "../site",
            "site/../etc",
            "site//assets",
            "site/",
            ".",
            "..",
            "site\\sub",
            "site\0sub",
        ] {
            assert!(
                validate_publish_root(hostile).is_err(),
                "{hostile:?} must be rejected"
            );
        }
        let mut project = test_project("Rooted Site", "import");
        project.payload = serde_json::json!({ "publish_root": "site" });
        assert_eq!(
            project_publish_root(&project).expect("project publish root"),
            Some("site".to_string())
        );
    }

    #[test]
    fn strip_publish_root_filters_outside_and_rejects_traversal() {
        assert_eq!(
            strip_publish_root("site/index.html", Some("site")).expect("strip root file"),
            Some("index.html".to_string())
        );
        assert_eq!(
            strip_publish_root("site/apps/app.js", Some("site")).expect("strip nested file"),
            Some("apps/app.js".to_string())
        );
        assert_eq!(
            strip_publish_root("README.md", Some("site")).expect("outside root"),
            None
        );
        assert_eq!(
            strip_publish_root("site2/index.html", Some("site")).expect("sibling prefix"),
            None
        );
        assert_eq!(
            strip_publish_root("site", Some("site")).expect("root entry"),
            None
        );
        for hostile in [
            "../index.html",
            "site/../index.html",
            "/index.html",
            "site\\index.html",
            "C:/site/index.html",
            "d:site/index.html",
            "site//index.html",
        ] {
            assert!(
                strip_publish_root(hostile, Some("site")).is_err(),
                "{hostile:?} must be rejected"
            );
        }
    }

    /// #4518 — exercise the imported repository without a proxy deployment.
    #[test]
    #[ignore = "set FEATURES_WEBSITE_CHECKOUT to a clean generalbots/features-website checkout"]
    fn imported_features_website_publish_root_passes_proxy_checks() {
        let checkout = std::path::PathBuf::from(
            std::env::var_os("FEATURES_WEBSITE_CHECKOUT").expect("features website checkout"),
        );
        let mut project = test_project("Features Website", "import");
        project.payload = serde_json::json!({"publish_root": "site"});
        let root = project_publish_root(&project).expect("valid publish root");
        let files = materialize_git_archive(&checkout, "HEAD", &project, root.as_deref())
            .expect("materialize committed site");
        crate::proxy_sites::check_payload_limits(&files).expect("bounded static payload");
        crate::proxy_sites::check_serveability(&files, false).expect("index at site root");
        let index = files.iter().find(|file| file.path == "index.html").expect("root index");
        assert_eq!(index.content, std::fs::read(checkout.join("site/index.html")).unwrap());
        assert!(files.iter().any(|file| file.path.starts_with("apps/")));
        assert!(!files.iter().any(|file| file.path.starts_with("site/")));
    }

    #[test]
    fn materialize_git_archive_strips_publish_root_to_repository_root() {
        let base =
            std::env::temp_dir().join(format!("vibe-deploy-root-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).expect("create temp repo");
        run_git(&base, &["init", "-b", "main"]);
        std::fs::create_dir_all(base.join("site/apps")).expect("create site tree");
        std::fs::create_dir_all(base.join("docs")).expect("create docs tree");
        std::fs::write(base.join("README.md"), b"root readme").expect("write readme");
        std::fs::write(base.join("site/index.html"), b"<!doctype html>").expect("write index");
        std::fs::write(base.join("site/apps/app.js"), b"console.log('ok')").expect("write app");
        std::fs::write(base.join("docs/guide.md"), b"guide").expect("write docs");
        run_git(&base, &["add", "-A"]);
        run_git(
            &base,
            &[
                "-c",
                "user.name=Vibe Test",
                "-c",
                "user.email=vibe@test.local",
                "commit",
                "-m",
                "import features-website layout",
            ],
        );
        let project = test_project("Features Website", "import");
        let files = materialize_git_archive(&base, "HEAD", &project, Some("site"))
            .expect("materialize publish root");
        crate::proxy_sites::check_serveability(&files, false).expect("static site can serve /");
        let mut paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
        paths.sort();
        assert_eq!(
            paths,
            vec!["apps/app.js".to_string(), "index.html".to_string()]
        );
        let index = files
            .iter()
            .find(|file| file.path == "index.html")
            .expect("stripped index.html present");
        assert_eq!(index.content.as_slice(), &b"<!doctype html>"[..]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn materialize_git_archive_rejects_symlink_inside_publish_root() {
        let base =
            std::env::temp_dir().join(format!("vibe-deploy-link-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&base).expect("create temp repo");
        run_git(&base, &["init", "-b", "main"]);
        std::fs::create_dir_all(base.join("site")).expect("create site dir");
        std::fs::write(base.join("site/index.html"), b"ok").expect("write index");
        run_git(&base, &["add", "-A"]);
        run_git(
            &base,
            &[
                "-c",
                "user.name=Vibe Test",
                "-c",
                "user.email=vibe@test.local",
                "commit",
                "-m",
                "base site",
            ],
        );
        std::os::unix::fs::symlink("/etc/passwd", base.join("site/leak")).expect("create link");
        run_git(&base, &["add", "-A"]);
        run_git(
            &base,
            &[
                "-c",
                "user.name=Vibe Test",
                "-c",
                "user.email=vibe@test.local",
                "commit",
                "-m",
                "add symlink",
            ],
        );
        let project = test_project("Linked Website", "import");
        let err = materialize_git_archive(&base, "HEAD", &project, Some("site"))
            .expect_err("symlink under publish root must be rejected");
        assert!(
            err.contains("contains a symlink entry: site/leak"),
            "unexpected error: {err}"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn import_and_github_materialize_committed_head_not_worktree() {
        // Use unique project workspace directories so this exercises the full
        // materialize_files -> git_checkout -> deploy_revision path without
        // changing the process-wide workspace root or relying on network.
        let root = std::env::temp_dir().join(format!("vibe-4516-{}", uuid::Uuid::new_v4()));
        let previous = crate::harness::set_workspace_root(&root);
        for mode in ["import", "github"] {
            let project_name = format!("vibe-4516-{mode}-{}", uuid::Uuid::new_v4());
            let project = test_project(&project_name, mode);
            let workspace = crate::harness::ensure_workspace(
                &crate::vm_lifecycle::VmLifecycle::project_slug(&project.name),
            )
            .expect("create isolated project workspace");
            run_git(&workspace, &["init", "-b", "main"]);
            std::fs::write(workspace.join("index.html"), "committed-head")
                .expect("write committed file");
            run_git(&workspace, &["add", "-A"]);
            run_git(
                &workspace,
                &[
                    "-c",
                    "user.name=Vibe Test",
                    "-c",
                    "user.email=vibe@test.local",
                    "commit",
                    "-m",
                    "initial",
                ],
            );
            // Uncommitted workspace edits must never be materialized.
            std::fs::write(workspace.join("index.html"), "uncommitted-edit")
                .expect("dirty edit");
            std::fs::write(workspace.join("dirty-only.txt"), "secret")
                .expect("dirty file");

            let files = materialize_files(&project, None)
                .unwrap_or_else(|error| panic!("{mode}: outer materialize_files failed: {error}"));
            let index = files
                .iter()
                .find(|file| file.path == "index.html")
                .expect("committed index.html present");
            assert_eq!(index.content.as_slice(), &b"committed-head"[..]);
            assert!(
                !files.iter().any(|file| file.path == "dirty-only.txt"),
                "{mode}: uncommitted file leaked into deploy payload"
            );
        }
        crate::harness::restore_workspace_root(previous);
        std::fs::remove_dir_all(root).expect("remove test workspaces");
    }

    #[test]
    fn materialize_native_project_falls_back_to_workspace() {
        let p = test_project("Native Site 2", "native");
        // Native mode: git_checkout rejects, materialize falls back to the
        // workspace walk (which may be empty — that is the legacy contract).
        let files = materialize_files(&p, None);
        assert!(files.is_ok());
    }
}
