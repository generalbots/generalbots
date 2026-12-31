use super::support::{find_index, read, require_text};

fn normalize_candidate(candidate: &str) -> String {
    let lowered = candidate.to_lowercase();
    let mut name = String::new();
    for ch in lowered.chars() {
        let mapped = match ch {
            'a'..='z' | '0'..='9' | '-' | '_' | '.' => Some(ch),
            ' ' => Some('-'),
            _ => None,
        };
        let Some(ch) = mapped else {
            continue;
        };
        if ch == '-' && (name.is_empty() || name.ends_with('-')) {
            continue;
        }
        name.push(ch);
    }
    name.trim_end_matches('-').to_string()
}

fn derive_from_request(raw: Option<&str>, email: &str) -> Result<String, String> {
    let candidate = match raw.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => name.to_lowercase(),
        None => {
            let local = match email.split('@').next() {
                Some(value) => value,
                None => "default",
            };
            local.to_string()
        }
    };
    let name = normalize_candidate(&candidate);
    if name.is_empty() {
        return Err("The bot name must contain at least one letter or digit.".to_string());
    }
    Ok(name)
}

fn normalize_bot_address(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Enter a bot name with at least one letter or digit.".to_string());
    }
    if trimmed.chars().count() > 120 {
        return Err("The bot name is too long. Use 63 characters or fewer.".to_string());
    }
    let normalized = normalize_candidate(trimmed);
    if normalized.is_empty() {
        return Err("The bot name must contain at least one letter or digit.".to_string());
    }
    if normalized.chars().count() > 63 {
        return Err("The bot address must be 63 characters or fewer.".to_string());
    }
    Ok(normalized)
}

fn collision_suggestions(base: &str, taken: &[String], limit: usize) -> Vec<String> {
    let mut suggestions = Vec::new();
    let mut index: u32 = 2;
    while suggestions.len() < limit && index < 10_000 {
        let suffix = format!("-{index}");
        let max_base = 63usize.saturating_sub(suffix.len());
        let truncated: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{}", truncated.trim_end_matches('-'), suffix);
        if !taken.iter().any(|name| name == &candidate) && !suggestions.contains(&candidate) {
            suggestions.push(candidate);
        }
        index += 1;
    }
    suggestions
}

fn safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 120
        && value != "."
        && value != ".."
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || matches!(ch, '-' | '_' | '.'))
        && !value.contains("..")
}

struct Layout {
    bucket: String,
    workspace_prefix: String,
    bot_prefix: String,
}

fn layout(org_slug: &str, branch_slug: &str, bot_slug: &str) -> Result<Layout, String> {
    for (label, value) in [("organization", org_slug), ("workspace", branch_slug), ("bot", bot_slug)] {
        if !safe_segment(value) {
            return Err(format!("The {label} address is not valid for Drive storage."));
        }
    }
    let bucket_label = match org_slug.strip_suffix("-org") {
        Some(label) => label,
        None => org_slug,
    };
    let workspace_prefix = format!("{branch_slug}.gbai/");
    let bot_prefix = format!("{workspace_prefix}{bot_slug}.");
    Ok(Layout {
        bucket: format!("{bucket_label}.gborg"),
        workspace_prefix,
        bot_prefix,
    })
}

fn owns_key(layout: &Layout, key: &str) -> bool {
    ["gbdialog/", "gbkb/", "gbdrive/", "gbot/"]
        .iter()
        .any(|suffix| key.starts_with(&format!("{}{suffix}", layout.bot_prefix)))
}

fn normalize_template_id(requested: Option<&str>) -> Result<String, String> {
    let raw = match requested.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value,
        None => "core/default.gbai",
    };
    if raw.len() > 160
        || raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains('\0')
        || raw.contains("//")
    {
        return Err("template_unavailable".to_string());
    }
    let parts: Vec<&str> = raw
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.is_empty() || parts.iter().any(|part| *part == "..") {
        return Err("template_unavailable".to_string());
    }
    Ok(parts.join("/"))
}

fn plan_id_from_subscription(description: Option<&str>, amount_is_zero: bool) -> String {
    let Some(description) = description else {
        if amount_is_zero {
            return "free".to_string();
        }
        return "shared".to_string();
    };
    let lower = description.to_lowercase();
    if lower.contains("private") {
        "private-cloud".to_string()
    } else if lower.contains("shared") || lower.contains("standard") {
        "shared".to_string()
    } else if lower.contains("free") || amount_is_zero {
        "free".to_string()
    } else {
        "shared".to_string()
    }
}

fn allowance_for(plan_id: &str, used: u64, pending: u64) -> (Option<u64>, Option<u64>, bool) {
    let limit: Option<u64> = match plan_id {
        "free" => Some(1),
        "shared" => Some(5),
        "private-cloud" => None,
        _ => Some(1),
    };
    let remaining = match limit {
        Some(value) => Some(value.saturating_sub(used.saturating_add(pending))),
        None => None,
    };
    let at_limit = matches!(remaining, Some(0));
    (limit, remaining, at_limit)
}

#[test]
fn issue_4232_server_naming_placement_quota_and_errors() {
    let name = read("botserver/crates/botcloud/src/bot_create/name.rs");
    let placement = read("botserver/crates/botcloud/src/bot_create/placement.rs");
    let quota = read("botserver/crates/botcloud/src/bot_create/quota.rs");
    let types = read("botserver/crates/botcloud/src/bot_create/types.rs");
    let service = read("botserver/crates/botcloud/src/bot_create/service.rs");
    let status = read("botserver/crates/botcloud/src/bot_create/service_status.rs");
    let quota_db = read("botserver/crates/botcloud/src/bot_create/quota_db.rs");
    let service_db = read("botserver/crates/botcloud/src/bot_create/service_db.rs");
    let api = read("botserver/crates/botcloud/src/api/bot_create_api.rs");

    for needle in [
        "pub const MAX_BOT_ADDRESS_LEN: usize = 63;",
        "'a'..='z' | '0'..='9' | '-' | '_' | '.' => Some(c),",
        "' ' => Some('-'),",
        "pub(crate) fn derive_from_request",
        "pub fn normalize_bot_address",
        "pub fn collision_suggestions",
        "pub fn request_fingerprint",
        "\"Enter a bot name with at least one letter or digit.\"",
        "\"The bot name is too long. Use 63 characters or fewer.\"",
        "\"The bot name must contain at least one letter or digit.\"",
        "\"The bot address must be {MAX_BOT_ADDRESS_LEN} characters or fewer.\"",
    ] {
        require_text(&name, needle, "shared bot naming policy");
    }
    assert_eq!(normalize_bot_address("  My Assistant  "), Ok("my-assistant".to_string()));
    assert_eq!(normalize_bot_address("acme_inc.v2"), Ok("acme_inc.v2".to_string()));
    assert_eq!(
        normalize_bot_address("<svg/onload=alert(1)>"),
        Ok("svgonloadalert1".to_string())
    );
    assert!(normalize_bot_address("<>\"'\\").is_err());
    assert_eq!(
        normalize_bot_address("   "),
        Err("Enter a bot name with at least one letter or digit.".to_string())
    );
    assert_eq!(
        normalize_bot_address(&"a".repeat(64)),
        Err("The bot address must be 63 characters or fewer.".to_string())
    );
    assert_eq!(
        normalize_bot_address(&"a".repeat(121)),
        Err("The bot name is too long. Use 63 characters or fewer.".to_string())
    );
    assert_eq!(
        derive_from_request(None, "Jane.Doe@example.com"),
        Ok("jane.doe".to_string())
    );
    assert_eq!(
        derive_from_request(Some("o'brien & sons"), "a@b.c"),
        Ok("obrien-sons".to_string())
    );
    assert!(derive_from_request(Some("<>\"'\\"), "a@b.c").is_err());
    let taken = vec![
        "zephyr".to_string(),
        "zephyr-2".to_string(),
        "zephyr-3".to_string(),
    ];
    assert_eq!(
        collision_suggestions("zephyr", &taken, 2),
        vec!["zephyr-4".to_string(), "zephyr-5".to_string()]
    );
    let long = "x".repeat(63);
    let suggestions = collision_suggestions(&long, &[], 1);
    assert_eq!(suggestions.len(), 1);
    assert!(suggestions[0].chars().count() <= 63);
    assert!(suggestions[0].ends_with("-2"));

    for needle in [
        "pub const RECOMMENDED_TEMPLATE: &str = \"core/default.gbai\";",
        "pub struct BotDriveLayout",
        "strip_suffix(\"-org\")",
        "format!(\"{branch_slug}.gbai/\")",
        "let bot_prefix = format!(\"{workspace_prefix}{bot_slug}.\");",
        "[\"gbdialog/\", \"gbkb/\", \"gbdrive/\", \"gbot/\"]",
        "pub fn owns_key(&self, key: &str) -> bool",
        "pub fn normalize_template_id",
        "raw.contains(\"//\")",
        "parts.iter().any(|part| *part == \"..\")",
    ] {
        require_text(&placement, needle, "bot Drive placement contract");
    }
    let acme = match layout("acme", "sales", "zephyr") {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "layout failed: {error}");
            Layout { bucket: String::new(), workspace_prefix: String::new(), bot_prefix: String::new() }
        }
    };
    assert_eq!(acme.bucket, "acme.gborg");
    assert_eq!(acme.workspace_prefix, "sales.gbai/");
    assert_eq!(acme.bot_prefix, "sales.gbai/zephyr.");
    assert!(owns_key(&acme, "sales.gbai/zephyr.gbdrive/report.pdf"));
    assert!(!owns_key(&acme, "sales.gbai/zephyr-two.gbdrive/report.pdf"));
    assert!(!owns_key(&acme, "sales.gbai/other.gbdialog/start.bas"));
    assert_eq!(layout("acme-org", "sales", "zephyr").ok().map(|l| l.bucket), Some("acme.gborg".to_string()));
    assert!(layout("acme", "../other", "zephyr").is_err());
    assert!(layout("acme", "sales", "../zephyr").is_err());
    assert!(layout("acme", "sales", "").is_err());
    assert_eq!(
        normalize_template_id(None),
        Ok("core/default.gbai".to_string())
    );
    assert_eq!(
        normalize_template_id(Some("./sales/./helpdesk.gbai")),
        Ok("sales/helpdesk.gbai".to_string())
    );
    for hostile in ["../secret.gbai", "/etc/passwd", "a\\b.gbai", "core//default.gbai"] {
        assert!(normalize_template_id(Some(hostile)).is_err(), "{hostile} refused");
    }

    for needle in [
        "pub const FREE_PLAN_ID: &str = \"free\";",
        "pub const STANDARD_PLAN_ID: &str = \"shared\";",
        "pub const PRIVATE_PLAN_ID: &str = \"private-cloud\";",
        "pub fn plan_id_from_subscription",
        "pub fn allowance_for",
        "pub fn standard_comparison_for",
        "if plan_id != FREE_PLAN_ID {",
        "allowance_with_limit(plan_id, bot_limit_for_plan(plan_id), used, pending)",
        "evaluate_bot_slots(limit, used, pending)",
        "display_name: \"Standard\".to_string()",
        "\"/cloud/plans?plan=shared\"",
        "\"/cloud/checkout?plan=shared\"",
    ] {
        require_text(&quota, needle, "bot create quota policy");
    }
    assert_eq!(plan_id_from_subscription(Some("Free Plan"), true), "free");
    assert_eq!(plan_id_from_subscription(Some("shared - 14 Day Trial"), false), "shared");
    assert_eq!(plan_id_from_subscription(Some("Standard - 14 Day Trial"), false), "shared");
    assert_eq!(plan_id_from_subscription(Some("private-cloud - custom"), false), "private-cloud");
    assert_eq!(plan_id_from_subscription(None, true), "free");
    assert_eq!(plan_id_from_subscription(None, false), "shared");
    assert_eq!(allowance_for("free", 0, 0), (Some(1), Some(1), false));
    assert_eq!(allowance_for("free", 1, 0), (Some(1), Some(0), true));
    assert_eq!(allowance_for("free", 0, 1), (Some(1), Some(0), true));
    assert_eq!(allowance_for("shared", 4, 0), (Some(5), Some(1), false));

    for needle in [
        "pub const STATUS_PENDING: &str = \"pending\";",
        "pub const STATUS_READY: &str = \"ready\";",
        "pub const STATUS_FAILED: &str = \"failed\";",
        "pub const ERR_OWNER_REQUIRED: &str = \"owner_required\";",
        "pub const ERR_INVALID_NAME: &str = \"invalid_bot_name\";",
        "pub const ERR_NAME_TAKEN: &str = \"bot_name_taken\";",
        "pub const ERR_TEMPLATE_UNAVAILABLE: &str = \"template_unavailable\";",
        "pub const ERR_QUOTA_EXCEEDED: &str = \"bot_quota_exceeded\";",
        "pub const ERR_CREATION_CONFLICT: &str = \"creation_id_conflict\";",
        "pub const ERR_DESTINATION_FORBIDDEN: &str = \"destination_forbidden\";",
        "pub const ERR_CLEANUP_PENDING: &str = \"cleanup_pending\";",
        "pub const ERR_NOT_FOUND: &str = \"bot_creation_not_found\";",
        "pub struct BotCreateRequest",
        "pub enum BotCreateError",
        "impl IntoResponse for BotCreateError",
        "Self::QuotaExceeded { .. } => StatusCode::PAYMENT_REQUIRED,",
        "Self::NameCollision { .. } | Self::CreationConflict | Self::CleanupPending => {",
        "object.insert(\"retryable\".to_string(), serde_json::json!(true));",
        "Compare Standard for more bots, or delete a bot before trying again.",
    ] {
        require_text(&types, needle, "bot create error contract");
    }

    let lock = find_index(&service, "advisory_lock_contract(conn,", "contract lock");
    let grant = find_index(&service, "scope.recheck_creation_grant(conn)?", "fresh permission");
    let replay = find_index(&service, "load_job(conn, request.creation_id)", "creation lookup");
    assert!(lock < grant && grant < replay, "check permission after locking and before replay or insert");

    for needle in [
        "if request.creation_id.is_nil()",
        "if !scope.capability.can_create",
        "BotCreateError::OwnerRequired",
        "advisory_lock_contract",
        "BotDriveLayout::new",
        "return Err(BotCreateError::CreationConflict);",
        "TxOutcome::Replayed(job)",
        "if job.reserved_slot",
        "return retry_released_job",
        "cleanup_bot(&cleanup_layout)",
        "mark_cleanup_pending",
        "BotCreateError::CleanupPending",
        "tokio::spawn",
        "run_provisioning_job",
        "StatusCode::ACCEPTED",
    ] {
        require_text(&service, needle, "bot creation service contract");
    }
    for needle in [
        "job.org_id != scope.org.id || (!platform_admin && job.branch_id != scope.branch.id)",
        "LIMIT 50",
        "spawn_reconcile_stale",
        "job.status == STATUS_PENDING",
    ] {
        require_text(&status, needle, "bot creation status scope contract");
    }
    for needle in [
        "status IN ('active', 'trialing')",
        "status IN ('pending', 'failed') AND p.reserved_slot = true",
        "resolve_partner_contract_with_conn(",
        "branch_id: Some(branch_id)",
        "allowance_with_limit(&plan_id, pin.policy.bots, used, pending)",
        "allowance.at_limit && policy.is_none()",
        "bot-create:",
        "pg_advisory_xact_lock(hashtext($1))",
        "collision_taken_near",
        "for index in 2..=12u32",
    ] {
        require_text(&quota_db, needle, "bot quota database contract");
    }
    for needle in [
        "pub fn is_retryable(&self) -> bool",
        "self.status == STATUS_FAILED",
    ] {
        require_text(&service_db, needle, "retryable only failed jobs");
    }
    for needle in [
        "get_bot_create_context",
        "create_bot_json",
        "get_bot_creation",
        "list_bot_creations",
        "accept_bot_creation",
        "serde_json::json!({ \"creations\": creations })",
    ] {
        require_text(&api, needle, "bot create JSON API contract");
    }
}
