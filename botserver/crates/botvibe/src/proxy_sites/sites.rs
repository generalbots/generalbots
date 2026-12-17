//! `proxy_sites::sites` — split per #1443 (AGENTS.md 450-line rule).

use super::*;
use crate::publish::{
    check_payload_budget, format_payload_diagnostics, static_site_budget, BudgetViolation,
    PayloadFile, PayloadFileMeta, STATIC_SITE_MAX_FILES, STATIC_SITE_MAX_SINGLE_FILE_BYTES,
};
use uuid::Uuid;

pub(crate) const SECTION_BEGIN: &str =
    "# BEGIN GB VIBE SITES (auto-managed by botserver — do not edit)";

pub(crate) const SECTION_END: &str = "# END GB VIBE SITES";

pub(crate) const MAX_FILES: usize = STATIC_SITE_MAX_FILES;

pub(crate) const MAX_SINGLE_FILE_BYTES: usize = STATIC_SITE_MAX_SINGLE_FILE_BYTES as usize;

/// Tenant-agnostic base slug: same sanitizer as the ALM repo name. Kept
/// separate so reserved-name validation still sees the bare project name —
/// appending a tenant tag must never turn a reserved name like `admin` into
/// an accepted one.
pub(crate) fn site_slug_base(project_name: &str) -> String {
    crate::vm_lifecycle::VmLifecycle::project_slug(project_name)
}

/// #2648 — site directory/host slug, scoped by the owning tenant. Two
/// branches may legally own a project with the same name, so the slug carries
/// the same 8-char branch tag the VM container name uses. Everything downstream
/// (`SiteTarget` dir + host, systemd unit, python port, Caddy block) derives
/// from this slug and is therefore tenant-isolated as well.
///
/// Length: `alm_repo` caps the base at 32 chars, so the tagged slug is at
/// most 41 chars (46 for the `-test` twin) — inside the 63-char DNS label
/// limit enforced by [`validate_slug`].
pub fn site_slug(project_name: &str, branch_id: Uuid) -> String {
    format!(
        "{}-{}",
        site_slug_base(project_name),
        crate::vm_lifecycle::VmLifecycle::tenant_tag(branch_id)
    )
}

/// systemd unit name for a site env: `{slug}` for production, `{slug}-test`
/// for the test twin.
pub(crate) fn site_unit_name(slug: &str, env: SiteEnv) -> String {
    match env {
        SiteEnv::Production => slug.to_string(),
        SiteEnv::Test => format!("{slug}-test"),
    }
}

/// Decode a workspace file entry's content. The canonical producer
/// (`walk_workspace`) serializes raw bytes (a JSON array of numbers), but
/// accept a plain string too so callers passing text payloads work.
pub(crate) fn payload_bytes(entry: &serde_json::Value) -> Result<Vec<u8>, String> {
    let content = &entry["content"];
    if let Ok(bytes) = serde_json::from_value::<Vec<u8>>(content.clone()) {
        return Ok(bytes);
    }
    if let Some(text) = content.as_str() {
        return Ok(text.as_bytes().to_vec());
    }
    Err(format!(
        "payload decode: unsupported content for '{}'",
        entry["path"].as_str().unwrap_or("")
    ))
}

/// One entry that can be validated against the static-site payload budget:
/// either a JSON workspace artifact or a materialized raw-bytes file.
pub(crate) trait PayloadLimitEntry {
    fn payload_path(&self) -> &str;
    fn payload_size(&self) -> Result<u64, String>;
}

impl PayloadLimitEntry for serde_json::Value {
    fn payload_path(&self) -> &str {
        self["path"].as_str().unwrap_or("")
    }

    fn payload_size(&self) -> Result<u64, String> {
        payload_bytes(self).map(|bytes| bytes.len() as u64)
    }
}

impl PayloadLimitEntry for PayloadFile {
    fn payload_path(&self) -> &str {
        &self.path
    }

    fn payload_size(&self) -> Result<u64, String> {
        Ok(self.content.len() as u64)
    }
}

/// Enterprise payload caps: enforce size/file limits BEFORE transferring so
/// a runaway agent can never fill the proxy disk. Errors include actual
/// bytes/files plus the largest files and top-level directories (#4517).
pub(crate) fn check_payload_limits<T: PayloadLimitEntry>(files: &[T]) -> Result<(), String> {
    let mut metas = Vec::with_capacity(files.len());
    for file in files {
        metas.push(PayloadFileMeta {
            path: file.payload_path().to_string(),
            bytes: file.payload_size()?,
        });
    }
    let diagnostics = format_payload_diagnostics(&metas);
    let budget = static_site_budget();
    debug_assert_eq!(budget.max_files, MAX_FILES);
    debug_assert_eq!(
        budget.max_single_file_bytes as usize,
        MAX_SINGLE_FILE_BYTES
    );
    debug_assert_eq!(
        budget.max_total_bytes as usize,
        super::caddy::MAX_TOTAL_BYTES
    );
    match check_payload_budget(&metas, budget) {
        Ok(()) => Ok(()),
        Err(BudgetViolation::TooManyFiles { count, limit }) => Err(format!(
            "payload has {count} files; the limit is {limit} — trim the workspace or publish to a VM; {diagnostics}"
        )),
        Err(BudgetViolation::FileTooLarge {
            path,
            bytes,
            limit,
        }) => Err(format!(
            "file '{path}' is {bytes} bytes; the per-file limit is {limit}; {diagnostics}"
        )),
        Err(BudgetViolation::TotalTooLarge { total_bytes, limit }) => Err(format!(
            "payload is {total_bytes} bytes; the per-site limit is {limit} — publish to a VM instead; {diagnostics}"
        )),
    }
}

/// Serveability precheck: a static site without index.html can only 404 at
/// `/`; a python site without app.py has no entrypoint. Refuse early with
/// actionable errors.
pub(crate) fn check_serveability<T: PayloadLimitEntry>(
    files: &[T],
    python: bool,
) -> Result<(), String> {
    let names: HashSet<String> = files
        .iter()
        .map(|f| f.payload_path().to_string())
        .filter(|path| !path.is_empty())
        .collect();
    if python {
        if !names.contains("app.py") {
            return Err(
                "python publish requires an app.py at the workspace root (the proxy runs it directly)"
                    .to_string(),
            );
        }
    } else if !names.contains("index.html") {
        return Err(
            "static publish requires an index.html at the workspace root (the proxy serves it at /)"
                .to_string(),
        );
    }
    Ok(())
}

/// Slice out the current managed section (everything between markers, or
/// empty when markers are absent — fresh setups append at the tail).
pub(crate) fn extract_section(original: &str) -> String {
    match (original.find(SECTION_BEGIN), original.find(SECTION_END)) {
        (Some(b), Some(e)) if e >= b => original[b + SECTION_BEGIN.len()..e].to_string(),
        _ => String::new(),
    }
}
