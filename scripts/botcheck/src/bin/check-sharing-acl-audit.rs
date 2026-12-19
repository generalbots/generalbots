//! Offline static audit of the enterprise-sharing / object-ACL surface (#2452).
//!
//! Port of scripts/check_sharing_acl_audit.py. Reads Rust source only; it never
//! starts a server, contacts the network or drives a browser.

use regex::Regex;
use std::collections::HashMap;
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DOCS_SRC: &str = "botserver/crates/botdocs/src";
const DOC_STORAGE: &str = "botserver/crates/botdocs/src/storage_drive.rs";
const DOC_AST: &str = "botserver/crates/botdocs/src/handlers_api/ast.rs";
const ACL_MODEL: &str = "botserver/crates/botdocs/src/access_control/model.rs";
const DECISION: &str = "botserver/crates/botdocs/src/access_control/decision.rs";
const SHARED_LINK: &str = "botserver/crates/botdocs/src/shared_link.rs";
const COLLAB_ROUTES: &str = "botserver/src/main_module/routes/collab_routes";
const COLLAB_DTO: &str = "botserver/src/main_module/routes/collab_routes/dto.rs";
const COLLAB_PERMISSIONS: &str = "botserver/src/main_module/routes/collab_routes/permissions.rs";
const COLLAB_TRANSFER: &str = "botserver/src/main_module/routes/collab_routes/transfer.rs";
const COLLAB_MOD: &str = "botserver/src/main_module/routes/collab_routes/mod.rs";
const OFFICE_OWNER: &str = "botserver/src/security/office_owner.rs";

#[derive(Debug)]
struct AuditFailure {
    assertion: String,
    detail: String,
}

impl AuditFailure {
    fn new(assertion: &str, detail: impl Into<String>) -> Self {
        Self { assertion: assertion.to_string(), detail: detail.into() }
    }
}

impl fmt::Display for AuditFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.assertion, self.detail)
    }
}

fn require(condition: bool, assertion: &str, detail: impl Into<String>) -> Result<(), AuditFailure> {
    if condition {
        Ok(())
    } else {
        Err(AuditFailure::new(assertion, detail))
    }
}

fn compile(pattern: &str) -> Result<Regex, AuditFailure> {
    Regex::new(pattern).map_err(|e| AuditFailure::new("regex", e.to_string()))
}

fn source(root: &Path, rel: &str) -> Result<String, AuditFailure> {
    fs::read_to_string(root.join(rel))
        .map_err(|e| AuditFailure::new("source-readable", format!("cannot read {rel}: {e}")))
}

fn line_of(text: &str, pattern: &str) -> Result<Option<usize>, AuditFailure> {
    let re = compile(pattern)?;
    for (i, line) in text.lines().enumerate() {
        if re.is_match(line) {
            return Ok(Some(i + 1));
        }
    }
    Ok(None)
}

fn lines_of(text: &str, pattern: &str) -> Result<Vec<usize>, AuditFailure> {
    let re = compile(pattern)?;
    Ok(text
        .lines()
        .enumerate()
        .filter(|(_, line)| re.is_match(line))
        .map(|(i, _)| i + 1)
        .collect())
}

fn struct_block(text: &str, name: &str, assertion: &str) -> Result<String, AuditFailure> {
    let pattern = format!(r"(?s)pub struct {}\s*\{{(.*?)\n\}}", regex::escape(name));
    let re = compile(&pattern)?;
    let captures = match re.captures(text) {
        Some(c) => c,
        None => return Err(AuditFailure::new(assertion, format!("struct {name} not found"))),
    };
    match captures.get(1) {
        Some(g) => Ok(g.as_str().to_string()),
        None => Err(AuditFailure::new(assertion, format!("struct {name} not found"))),
    }
}

fn prefix_chars(s: &str, end: usize, count: usize) -> &str {
    if end > s.len() || !s.is_char_boundary(end) {
        return "";
    }
    let mut start = end;
    for ch in s[..end].chars().rev().take(count) {
        start -= ch.len_utf8();
    }
    &s[start..end]
}

fn window_chars(s: &str, start: usize, count: usize) -> &str {
    if start > s.len() || !s.is_char_boundary(start) {
        return "";
    }
    let mut end = start;
    for ch in s[start..].chars().take(count) {
        end += ch.len_utf8();
    }
    &s[start..end]
}

fn collect_rs(root: &Path, dir_rel: &str) -> Result<Vec<String>, AuditFailure> {
    let dir = root.join(dir_rel);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    walk(root, dir_rel, &mut out)?;
    out.sort_by(|a, b| a.split('/').collect::<Vec<_>>().cmp(&b.split('/').collect::<Vec<_>>()));
    Ok(out)
}

fn walk(root: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), AuditFailure> {
    let dir = root.join(rel);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) => return Err(AuditFailure::new("source-readable", format!("cannot read {rel}: {e}"))),
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => return Err(AuditFailure::new("source-readable", format!("cannot read {rel}: {e}"))),
        };
        let name = entry.file_name().to_string_lossy().to_string();
        let child = format!("{rel}/{name}");
        let path = entry.path();
        if path.is_dir() {
            walk(root, &child, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") && path.is_file() {
            out.push(child);
        }
    }
    Ok(())
}

fn check_owner_derivation(root: &Path) -> Result<String, AuditFailure> {
    let assertion = "object-read-owner-from-verified-requester";
    let text = source(root, DOC_STORAGE)?;
    let stamps = lines_of(&text, r"\bowner_id:\s*user_identifier\.to_string\(\),")?;
    require(
        stamps.len() >= 2,
        assertion,
        format!("expected >=2 owner_id assignments from user_identifier, found {stamps:?}"),
    )?;
    let request_owner = compile(r"\b(?:req|body|payload|request)\.")?;
    let text_lines: Vec<&str> = text.lines().collect();
    for number in lines_of(&text, r"\bowner_id:")? {
        let line = text_lines.get(number - 1).copied().unwrap_or("");
        require(
            !request_owner.is_match(line),
            assertion,
            format!("owner_id taken from a request field at {DOC_STORAGE}:{number}: {}", line.trim()),
        )?;
    }
    require(
        compile(r"get_user_docs_path\(user_identifier\)")?.is_match(&text),
        assertion,
        "storage namespace root is not derived from user_identifier",
    )?;
    require(
        compile(r"(?s)pub async fn load_document_from_drive\([^)]*user_identifier: &str")?
            .is_match(&text),
        assertion,
        "load_document_from_drive signature lost user_identifier",
    )?;

    let mut callers: Vec<String> = Vec::new();
    let def_re = compile(r"\bfn\s+$")?;
    let call_re = compile(r"load_document_from_drive\(")?;
    let arg_re = compile(r"load_document_from_drive\(\s*&?state\s*,\s*&?([A-Za-z_]\w*)")?;
    let req_body_re = compile(r"\b(?:req|body|payload)\.(?:owner_id|user_id|owner)\b")?;
    let parse_key_re = compile(r"Some\(\(owner,\s*\w+\)\)\s*=\s*parse_document_key\(")?;
    let users_prefix_re = compile(r"strip_prefix\(USERS_PREFIX\)")?;
    let user_id_call_re = compile(r"user\.id\(\)")?;
    let user_id_param_re = compile(r"user_id\s*:\s*&str")?;
    let resolve_owner_re = compile(r"resolve_owner\(")?;

    for rel in collect_rs(root, DOCS_SRC)? {
        let content = source(root, &rel)?;
        for matched in call_re.find_iter(&content) {
            let prefix = prefix_chars(&content, matched.start(), 40);
            if def_re.is_match(prefix) {
                continue;
            }
            let number = content[..matched.start()].matches('\n').count() + 1;
            let window = window_chars(&content, matched.start(), 160);
            let argument = match arg_re.captures(window) {
                Some(c) => c,
                None => {
                    return Err(AuditFailure::new(
                        assertion,
                        format!("cannot resolve the requester argument at {rel}:{number}"),
                    ))
                }
            };
            let name = argument.get(1).map(|g| g.as_str()).unwrap_or("");
            require(
                matches!(name, "user_id" | "owner_id" | "owner"),
                assertion,
                format!(
                    "object read at {rel}:{number} passes '{name}' as requester, expected a verified or server-derived id"
                ),
            )?;
            require(
                !req_body_re.is_match(window),
                assertion,
                format!("request-body identity used as requester at {rel}:{number}"),
            )?;
            if name == "owner_id" {
                require(
                    rel.contains("shared_link.rs") && resolve_owner_re.is_match(&content),
                    assertion,
                    format!("owner_id at {rel}:{number} is not server-resolved from the link row"),
                )?;
            } else if name == "owner" {
                require(
                    parse_key_re.is_match(&content)
                        && users_prefix_re.is_match(&content)
                        && !req_body_re.is_match(&content),
                    assertion,
                    format!("owner at {rel}:{number} is not derived from a server-side Drive key"),
                )?;
            } else {
                let has_verified_source =
                    user_id_call_re.is_match(&content) || user_id_param_re.is_match(&content);
                require(
                    has_verified_source,
                    assertion,
                    format!("{rel} has no verified user_id source for the read at :{number}"),
                )?;
            }
            callers.push(format!("{rel}:{number}"));
        }
    }
    require(
        callers.len() >= 10,
        assertion,
        format!("expected >=10 object read call sites, found {}", callers.len()),
    )?;
    let first = stamps.first().copied().unwrap_or(0);
    let second = stamps.get(1).copied().unwrap_or(0);
    Ok(format!(
        "{} owner_id stamps from user_identifier; {} read call sites pass a verified id (storage_drive.rs:{first},{second})",
        stamps.len(),
        callers.len()
    ))
}

fn check_owner_bypass_first(root: &Path) -> Result<String, AuditFailure> {
    let assertion = "owner-bypass-precedes-role-deny";
    let text = source(root, DECISION)?;
    let guard = line_of(&text, r"principal\.member_id\(\) == Some\(acl\.owner\.as_str\(\)\)")?;
    let allow = line_of(&text, r"return Decision::allow\(Reason::Owner\)")?;
    let (guard, allow) = match (guard, allow) {
        (Some(g), Some(a)) => (g, a),
        _ => {
            return Err(AuditFailure::new(
                assertion,
                "owner-bypass guard/allow not found in decide()",
            ))
        }
    };
    let mut denies: Vec<(&str, usize)> = Vec::new();
    for (label, pattern) in [
        ("cross-tenant", r"Reason::CrossTenant"),
        ("no-grant", r"Reason::NoGrant"),
        ("insufficient-role", r"Reason::InsufficientRole"),
        ("no-identity", r"Reason::NoIdentity"),
        ("link-token-mismatch", r"Reason::LinkTokenMismatch"),
    ] {
        let number = match line_of(&text, pattern)? {
            Some(n) => n,
            None => {
                return Err(AuditFailure::new(
                    assertion,
                    format!("deny branch {label} not found"),
                ))
            }
        };
        denies.push((label, number));
    }
    let helper = line_of(&text, r"fn decide_link\(")?;
    require(
        matches!(helper, Some(h) if guard < h),
        assertion,
        "owner bypass is not in the top-level decide()",
    )?;
    let first_deny = denies.iter().map(|(_, n)| *n).min().unwrap_or(0);
    let renders: Vec<String> = denies.iter().map(|(l, n)| format!("{l}={n}")).collect();
    let rendered_dict: Vec<String> = denies.iter().map(|(l, n)| format!("'{l}': {n}")).collect();
    require(
        guard < allow && allow < first_deny,
        assertion,
        format!(
            "owner bypass at decision.rs:{guard}/{allow} must precede first deny at :{first_deny} ({{{}}})",
            rendered_dict.join(", ")
        ),
    )?;
    Ok(format!(
        "decision.rs:{guard} guard -> :{allow} allow(Owner) before first deny at :{first_deny} ({})",
        renders.join(", ")
    ))
}

fn check_sharing_json_inputs(root: &Path) -> Result<String, AuditFailure> {
    let assertion = "no-untrusted-role-or-owner-in-sharing-json";
    let dto = source(root, COLLAB_DTO)?;
    let perm = source(root, COLLAB_PERMISSIONS)?;
    let transfer_src = source(root, COLLAB_TRANSFER)?;
    let mod_src = source(root, COLLAB_MOD)?;
    let owner_source = source(root, OFFICE_OWNER)?;
    let grant = struct_block(&dto, "GrantBody", assertion)?;
    struct_block(&dto, "TransferBody", assertion)?;
    let link = struct_block(&dto, "LinkBody", assertion)?;

    require(
        !link.contains("owner_id"),
        assertion,
        "LinkBody accepts a user-supplied owner_id",
    )?;
    let role_string = compile(r"\brole:\s*String")?;
    require(
        role_string.is_match(&grant) && role_string.is_match(&link),
        assertion,
        "expected role fields in GrantBody/LinkBody not found",
    )?;
    let editable = compile(r"(?s)fn valid_editable_role\(role: &str\) -> bool\s*\{(.*?)\}")?;
    let body = match editable.captures(&dto).and_then(|c| c.get(1)) {
        Some(g) => g.as_str().to_string(),
        None => return Err(AuditFailure::new(assertion, "valid_editable_role not found")),
    };
    require(
        compile(r#""viewer"\s*\|\s*"commenter"\s*\|\s*"editor""#)?.is_match(&body)
            && !body.contains("\"owner\""),
        assertion,
        "valid_editable_role must allow only viewer|commenter|editor (never owner)",
    )?;
    let validations = lines_of(&perm, r"valid_editable_role\(&req\.role\)")?;
    require(
        validations.len() >= 2,
        assertion,
        format!("expected >=2 handler-side role validations, found {validations:?}"),
    )?;
    require(
        compile(r"let owner_id = link_owner_id\(&user, &req\.resource_type\)")?.is_match(&perm),
        assertion,
        "link owner is not derived from the authenticated user",
    )?;
    require(
        compile(r"verified_owner_id\(user\)")?.is_match(&perm),
        assertion,
        "link_owner_id does not call the verified owner resolver",
    )?;
    require(
        compile(r"user\.user_id\.to_string\(\)")?.is_match(&owner_source),
        assertion,
        "verified_owner_id does not use the authenticated user id",
    )?;
    for rel in collect_rs(root, COLLAB_ROUTES)? {
        let content = source(root, &rel)?;
        if let Some(number) = line_of(&content, r"\breq\.owner_id\b")? {
            return Err(AuditFailure::new(
                assertion,
                format!("request-body owner_id accepted at {rel}:{number}"),
            ));
        }
    }

    let reexport = compile(r"pub use transfer::\*;")?;
    let route = compile(r#""/api/collab/permissions/transfer""#)?;
    require(
        reexport.is_match(&mod_src) && route.is_match(&mod_src),
        assertion,
        "transfer_ownership is not re-exported and routed by collab_routes/mod.rs",
    )?;
    let start = match transfer_src.find("pub async fn transfer_ownership") {
        Some(s) => s,
        None => return Err(AuditFailure::new(assertion, "transfer_ownership handler not found")),
    };
    let next_fn = transfer_src[start + 1..]
        .find("\npub async fn ")
        .map(|i| start + 1 + i);
    let cfg_test = transfer_src[start + 1..]
        .find("#[cfg(test)]")
        .map(|i| start + 1 + i);
    let bounds: Vec<usize> = [next_fn, cfg_test].into_iter().flatten().collect();
    let end = bounds.into_iter().min().unwrap_or(transfer_src.len());
    let segment = match transfer_src.get(start..end) {
        Some(s) => s,
        None => "",
    };
    let segment_start_line = transfer_src[..start].matches('\n').count() + 1;
    let guard_line = line_of(segment, r"if !owner_or_admin\(")?;
    let insert_line = line_of(segment, r"INSERT INTO resource_permissions")?;
    let (guard, insert) = match (guard_line, insert_line) {
        (Some(g), Some(i)) if g < i => (g, i),
        _ => {
            return Err(AuditFailure::new(
                assertion,
                "transfer_ownership must gate new_owner_id with owner_or_admin before the INSERT",
            ))
        }
    };
    let first_validation = validations.first().copied().unwrap_or(0);
    let second_validation = validations.get(1).copied().unwrap_or(0);

    let loc = |text: &str, pattern: &str| -> Result<usize, AuditFailure> {
        Ok(line_of(text, pattern)?.unwrap_or(0))
    };
    let shared_resolve = line_of(&source(root, SHARED_LINK)?, r"resolve_owner\(")?.unwrap_or(0);
    let exceptions = [
        format!(
            "EXCEPTION {COLLAB_DTO}:{} GrantBody.role and {COLLAB_DTO}:{} LinkBody.role are accepted from JSON but restricted to viewer|commenter|editor by {COLLAB_DTO}:{} and enforced at {COLLAB_PERMISSIONS}:{first_validation},{second_validation}",
            loc(&dto, "pub struct GrantBody")?,
            loc(&dto, "pub struct LinkBody")?,
            loc(&dto, "fn valid_editable_role")?
        ),
        format!(
            "EXCEPTION {COLLAB_DTO}:{} TransferBody.new_owner_id is accepted from JSON but only after the owner-or-admin gate at {COLLAB_TRANSFER}:{}, before the INSERT at {COLLAB_TRANSFER}:{}",
            loc(&dto, "pub struct TransferBody")?,
            segment_start_line + guard - 1,
            segment_start_line + insert - 1
        ),
        format!(
            "EXCEPTION {SHARED_LINK}:{shared_resolve} anonymous link reads use the owner recorded server-side at link creation (minted from the verified user), never a request-body field"
        ),
    ];
    Ok(format!(
        "no req.owner_id in collab handlers; link owner derived from verified user; documented exceptions:\n       {}",
        exceptions.join("\n       ")
    ))
}

fn check_link_credential_order(root: &Path) -> Result<String, AuditFailure> {
    let assertion = "link-credential-verified-before-content";
    let text = source(root, SHARED_LINK)?;
    let shape = line_of(&text, r"is_valid_token\(&token\)")?;
    let load = line_of(&text, r"load_link\(&state, &token\)")?;
    let expiry_call =
        line_of(&text, r"if link_is_expired\(link\.expires_at,\s*chrono::Utc::now\(\)\)")?;
    let expiry_helper = line_of(&text, r"fn link_is_expired\(")?;
    let expiry_boundary =
        line_of(&text, r"expires_at\.is_some_and\(\|deadline\|\s*now\s*>=\s*deadline\)")?;
    let read = line_of(&text, r"load_document_from_drive\(&state, &owner_id")?;
    let body_gate = line_of(&text, r"let content = body_for_link\(")?;
    let positions = [
        ("token shape check", shape),
        ("link lookup", load),
        ("expiry gate", expiry_call),
        ("document read", read),
        ("gated source body", body_gate),
    ];
    for (label, number) in positions {
        if number.is_none() {
            return Err(AuditFailure::new(
                assertion,
                format!("{label} not found in {SHARED_LINK}"),
            ));
        }
    }
    let shape = shape.unwrap_or(0);
    let load = load.unwrap_or(0);
    let expiry_call = expiry_call.unwrap_or(0);
    let read = read.unwrap_or(0);
    let body_gate = body_gate.unwrap_or(0);
    require(
        matches!((expiry_helper, expiry_boundary), (Some(h), Some(b)) if h < b && b < expiry_call),
        assertion,
        "link expiry helper is missing or not applied before the document read",
    )?;
    require(
        compile(r"(?s)SharedDocument\s*\{.*?\bcontent,\s*\n")?.is_match(&text),
        assertion,
        "the gated body is not the content returned in SharedDocument",
    )?;
    require(
        shape < load && load < expiry_call && expiry_call < read && read < body_gate,
        assertion,
        format!("link credential ordering violated: {}", render_positions(&positions)),
    )?;
    require(
        compile(r"FROM resource_links WHERE token = \$1")?.is_match(&text),
        assertion,
        "load_link does not bind the presented token to the lookup",
    )?;
    require(
        compile(r"\.ok_or_else\(not_found\)")?.is_match(&text),
        assertion,
        "an unknown token does not fail closed with 404",
    )?;
    let decision_text = source(root, DECISION)?;
    let equal = line_of(&decision_text, r"constant_time_eq\(&credential\.token, &link\.token\)")?;
    let grant = line_of(&decision_text, r"Reason::LinkGrant\(link\.role\)")?;
    let (equal, grant) = match (equal, grant) {
        (Some(e), Some(g)) if e < g => (e, g),
        _ => {
            return Err(AuditFailure::new(
                assertion,
                "decide_link grants a link role before verifying the token",
            ))
        }
    };
    Ok(format!(
        "shared_link.rs:{shape} shape -> :{load} lookup -> :{expiry_call} expiry -> :{read} read -> :{body_gate} gated body; decision.rs:{equal} token equality before :{grant} LinkGrant"
    ))
}

fn render_positions(positions: &[(&str, Option<usize>)]) -> String {
    let parts: Vec<String> = positions
        .iter()
        .map(|(label, number)| match number {
            Some(n) => format!("('{label}', {n})"),
            None => format!("('{label}', None)"),
        })
        .collect();
    format!("[{}]", parts.join(", "))
}

fn gap_docs_acl_denied(root: &Path) -> Result<String, AuditFailure> {
    let assertion = "gap-evidence-present";
    let ast = source(root, DOC_AST)?;
    let storage = source(root, DOC_STORAGE)?;
    let model = source(root, ACL_MODEL)?;
    let decision_text = source(root, DECISION)?;
    let evidence = [
        ("acl denial response", line_of(&ast, r#""code": "docs_acl_denied""#)?),
        ("denial call site", line_of(&ast, r"acl_denied\(decision\.reason\(\)\)")?),
        (
            "loader call",
            line_of(&ast, r"load_document_from_drive\(&state, &user_id, &doc_id\)")?,
        ),
        ("verified user id", line_of(&ast, r"let user_id = user\.id\(\)\.to_string\(\)")?),
        (
            "acl owner wiring",
            line_of(&ast, r"acl_from_permissions\(&state, &doc_id, &doc\.owner_id")?,
        ),
        ("Acl::new owner field", line_of(&model, r"owner:\s*owner\.into\(\)")?),
        ("owner stamp", line_of(&storage, r"owner_id:\s*user_identifier\.to_string\(\)")?),
        ("same-id principal", line_of(&ast, r"Principal::member\(user_id\.clone\(\)")?),
        (
            "owner bypass",
            line_of(&decision_text, r"principal\.member_id\(\) == Some\(acl\.owner\.as_str\(\)\)")?,
        ),
    ];
    let mut labels: HashMap<&str, usize> = HashMap::new();
    for (label, number) in evidence {
        match number {
            Some(n) => {
                labels.insert(label, n);
            }
            None => {
                return Err(AuditFailure::new(
                    assertion,
                    format!("evidence '{label}' is missing from the tree"),
                ))
            }
        }
    }
    let label = |key: &str| labels.get(key).copied().unwrap_or(0);
    Ok(format!(
        "docs_acl_denied (ast.rs:{}) is structurally unreachable in handle_docs_ast: storage_drive.rs:{} stamps owner_id from the same verified requester passed at ast.rs:{} (user.id() at ast.rs:{}); ast.rs:{} installs that id as acl.owner (model.rs:{}); ast.rs:{} builds a principal with the identical id, so decision.rs:{} always returns allow(Reason::Owner) and ast.rs:{} is never reached. Real browser ACL-denied UAT on this read path remains BLOCKED until a read path can load another owner's object.",
        label("acl denial response"),
        label("owner stamp"),
        label("loader call"),
        label("verified user id"),
        label("acl owner wiring"),
        label("Acl::new owner field"),
        label("same-id principal"),
        label("owner bypass"),
        label("denial call site")
    ))
}

fn repo_root() -> PathBuf {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::canonicalize(&base).unwrap_or(base)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = match args.first() {
        Some(arg) => {
            let path = PathBuf::from(arg);
            fs::canonicalize(&path).unwrap_or(path)
        }
        None => repo_root(),
    };
    let checks: [(&str, fn(&Path) -> Result<String, AuditFailure>); 4] = [
        ("object-read-owner-from-verified-requester", check_owner_derivation),
        ("owner-bypass-precedes-role-deny", check_owner_bypass_first),
        ("no-untrusted-role-or-owner-in-sharing-json", check_sharing_json_inputs),
        ("link-credential-verified-before-content", check_link_credential_order),
    ];
    let mut failures: Vec<AuditFailure> = Vec::new();
    for (name, check) in checks {
        match check(&root) {
            Ok(detail) => println!("[PASS] {name} — {detail}"),
            Err(exc) => {
                println!("[FAIL] {} — {}", exc.assertion, exc.detail);
                failures.push(exc);
            }
        }
    }
    match gap_docs_acl_denied(&root) {
        Ok(gap) => println!("[GAP ] docs-acl-denied-unreachable — {gap}"),
        Err(exc) => {
            println!("[FAIL] {} — {}", exc.assertion, exc.detail);
            failures.push(exc);
        }
    }
    if failures.is_empty() {
        println!(
            "RESULT: PASS (4/4 assertions) — 1 documented GAP, no browser evidence claimed"
        );
        ExitCode::SUCCESS
    } else {
        println!("RESULT: FAIL ({} violated assertion(s))", failures.len());
        ExitCode::from(1)
    }
}
