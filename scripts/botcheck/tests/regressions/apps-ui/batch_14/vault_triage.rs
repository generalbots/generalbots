use super::common::{read_rel, Checks};
use regex::Regex;
use std::collections::HashMap;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

struct Item {
    secret_present: bool,
    status: &'static str,
    can_reveal: bool,
    can_manage: bool,
    expires_at: Option<String>,
}

impl Default for Item {
    fn default() -> Self {
        Self {
            secret_present: true,
            status: "active",
            can_reveal: true,
            can_manage: true,
            expires_at: None,
        }
    }
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn iso_ms(ms: i64) -> String {
    let days = ms.div_euclid(DAY_MS);
    let rem = ms.rem_euclid(DAY_MS);
    let (y, m, d) = civil_from_days(days);
    let secs = rem / 1000;
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60,
        rem % 1000
    )
}

fn parse_iso_ms(raw: &str) -> Option<i64> {
    if raw.len() < 20 || !raw.ends_with('Z') {
        return None;
    }
    let y: i64 = raw.get(0..4)?.parse().ok()?;
    let m: i64 = raw.get(5..7)?.parse().ok()?;
    let d: i64 = raw.get(8..10)?.parse().ok()?;
    let hh: i64 = raw.get(11..13)?.parse().ok()?;
    let mm: i64 = raw.get(14..16)?.parse().ok()?;
    let ss: i64 = raw.get(17..19)?.parse().ok()?;
    let millis: i64 = raw
        .get(20..23)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Some(days_from_civil(y, m, d) * DAY_MS + (hh * 3600 + mm * 60 + ss) * 1000 + millis)
}

fn triage(item: Option<&Item>, now_ms: i64) -> &'static str {
    let review_window = 14 * DAY_MS;
    let item = match item {
        Some(item) => item,
        None => return "inaccessible",
    };
    if !item.secret_present {
        return "missing";
    }
    if item.status == "expired" || item.status == "archived" {
        return "review";
    }
    if let Some(raw) = &item.expires_at {
        if let Some(expires) = parse_iso_ms(raw) {
            if expires <= now_ms + review_window {
                return "review";
            }
        }
    }
    if item.can_reveal || item.can_manage {
        return "available";
    }
    "inaccessible"
}

#[test]
fn vault_triage_contract() {
    let mut checks = Checks::new();
    let html = read_rel("botui/ui/suite/vault/vault.html");
    let id_re = match Regex::new(r#"\bid="([^"]+)""#) {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "vault id regex: {error}");
            return;
        }
    };
    let ids: Vec<String> = id_re
        .captures_iter(&html)
        .filter_map(|c| c.get(1).map(|m| m.as_str().to_string()))
        .collect();
    let mut seen = std::collections::HashSet::new();
    let duplicates: Vec<String> = ids
        .iter()
        .filter(|id| !seen.insert((*id).clone()))
        .cloned()
        .collect();
    checks.check(duplicates.is_empty(), "vault.html has no duplicate ids");
    checks.check(ids.iter().any(|id| id == "vault-live"), "vault.html exposes vault-live");
    checks.check_eq(
        html.matches("id=\"vault-status\"").count(),
        1,
        "vault-status is only the filter select",
    );
    checks.check(
        Regex::new(r#"<button[^>]+data-vault-summary="review""#)
            .map(|re| re.is_match(&html))
            .unwrap_or(false),
        "review summary is an interactive filter",
    );

    let source = read_rel("botui/ui/suite/vault/modules/05_triage_access.js");
    checks.check(source.contains("Vault.triage = function (item)"), "05_triage_access defines Vault.triage");

    let now = parse_iso_ms("2026-12-16T12:00:00.000Z").unwrap_or(0);
    let item = |f: &dyn Fn(&mut Item)| -> Item {
        let mut item = Item::default();
        f(&mut item);
        item
    };
    checks.check_eq(triage(None, now), "inaccessible", "missing metadata is inaccessible");
    checks.check_eq(
        triage(Some(&item(&|i| i.secret_present = false)), now),
        "missing",
        "absent secret is missing",
    );
    checks.check_eq(
        triage(Some(&item(&|i| i.status = "expired")), now),
        "review",
        "expired record needs review",
    );
    checks.check_eq(
        triage(Some(&item(&|i| i.status = "archived")), now),
        "review",
        "archived record needs review",
    );
    checks.check_eq(
        triage(Some(&item(&|i| i.expires_at = Some(iso_ms(now - DAY_MS)))), now),
        "review",
        "past expiry needs review",
    );
    checks.check_eq(
        triage(Some(&item(&|i| i.expires_at = Some(iso_ms(now + 7 * DAY_MS)))), now),
        "review",
        "expiry inside review window needs review",
    );
    checks.check_eq(
        triage(Some(&item(&|i| i.expires_at = Some(iso_ms(now + 60 * DAY_MS)))), now),
        "available",
        "fresh credential is available",
    );
    checks.check_eq(
        triage(Some(&item(&|i| { i.can_reveal = false; i.can_manage = false })), now),
        "inaccessible",
        "viewer without reveal is inaccessible",
    );
    checks.check_eq(
        triage(Some(&item(&|i| { i.can_reveal = false; i.can_manage = true })), now),
        "available",
        "manager who can rotate is available",
    );

    let render = read_rel("botui/ui/suite/vault/modules/02_render.js");
    checks.check(render.contains("data-vault-masked=\"true\""), "inspector renders masked state");
    checks.check(
        Regex::new(r"if \(revealed\) \{\s*\n\s*html \+= Vault\.renderSecretBox")
            .map(|re| re.is_match(&render))
            .unwrap_or(false),
        "secret values only render after reveal",
    );
    let css = read_rel("botui/ui/suite/vault/vault.css");
    checks.check(
        !css.contains("data-masked=\"false\" .vault-secret-value"),
        "revealed values stay selectable",
    );

    let events = read_rel("botui/ui/suite/vault/modules/03_events.js");
    checks.check(events.contains("data-mask-now"), "revealed values can be hidden immediately");
    checks.check(
        Regex::new(r"Vault\.refresh = async function[\s\S]{0,300}clearReveal\(\)")
            .map(|re| re.is_match(&events))
            .unwrap_or(false),
        "reload masks an open reveal",
    );

    let locales = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"];
    let keys = [
        "vault-summary-missing",
        "vault-state-review",
        "vault-filter-review",
        "vault-triage-masked",
        "vault-reentry-title",
        "vault-mask-now",
        "vault-update-failed",
    ];
    let line_re = match Regex::new(r"(?m)^([a-z0-9-]+)\s*=\s*(.*)$") {
        Ok(re) => re,
        Err(error) => {
            assert!(false, "vault locale line regex: {error}");
            return;
        }
    };
    for locale in locales {
        let file = format!("botlib/locales/{locale}/ui-app-workflows.ftl");
        let text = read_rel(&file);
        let mut defined: HashMap<String, String> = HashMap::new();
        for cap in line_re.captures_iter(&text) {
            if let (Some(key), Some(value)) = (cap.get(1), cap.get(2)) {
                defined.insert(key.as_str().to_string(), value.as_str().trim().to_string());
            }
        }
        let missing: Vec<&str> = keys
            .iter()
            .copied()
            .filter(|key| !defined.contains_key(*key))
            .collect();
        checks.check(missing.is_empty(), &format!("{locale} defines triage keys"));
        if locale != "en" {
            checks.check(
                defined.get("vault-reentry-title").map(String::as_str) != Some("Guided secret re-entry"),
                &format!("{locale} translates re-entry title"),
            );
        }
    }
    checks.finish("vault_triage");
}
