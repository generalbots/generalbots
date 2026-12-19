use super::common::{read_repo, regex, Checks};
use super::theme_core::Theme;
use super::theme_choice::{Choice, Input, STORAGE_KEY};
use serde_json::Value;
use std::collections::BTreeMap;

fn stored(scheme: &str, accent: &str) -> String {
    format!("{{\"version\":1,\"scheme\":\"{scheme}\",\"accent\":\"{accent}\"}}")
}

fn entries(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

fn boot(entries_map: BTreeMap<String, String>, os_dark: bool, pathname: &str) -> Result<Theme, String> {
    let mut theme = Theme::new(entries_map, os_dark, pathname)?;
    theme.boot();
    Ok(theme)
}

fn verify(
    theme: &Theme,
    checks: &mut Checks,
    scheme: &str,
    accent: &str,
    prefix: &str,
) {
    checks.check(theme.current().as_str() == accent, format!("{prefix}: accent {accent}"));
    checks.check(
        theme.current_scheme().as_str() == scheme,
        format!("{prefix}: scheme {scheme}"),
    );
    checks.check(
        theme.attrs.get("data-theme").map(String::as_str) == Some(accent),
        format!("{prefix}: data-theme attribute"),
    );
    checks.check(
        theme.attrs.get("data-color-scheme").map(String::as_str) == Some(scheme),
        format!("{prefix}: data-color-scheme attribute"),
    );
    checks.check(
        theme.style_color_scheme.as_str() == scheme,
        format!("{prefix}: style.colorScheme"),
    );
}

pub fn check() -> Result<(), String> {
    let source = read_repo("botui/ui/suite/identity/theme.js")?;
    let mut checks = Checks::new();
    for needle in [
        "const STORAGE_KEY = \"gb-appearance\";",
        "function getBotId()",
        "function legacy(raw)",
        "function normalize(choice)",
        "function preview(choice)",
        "function cancel()",
        "async function set(choice)",
        "currentScheme: () => active.resolvedScheme",
    ] {
        checks.check(
            source.contains(needle),
            format!("theme.js missing expected contract: {needle}"),
        );
    }

    let appearance = regex(r"identity/theme\.js[^>]+data-suite-appearance")?;
    let boot_script = regex(r"<script>window\.GBThemeState\.boot\(\);<\/script>")?;
    for shell in ["desktop.html", "assistant/assistant.html"] {
        let html = read_repo(&format!("botui/ui/suite/{shell}"))?;
        checks.check(
            appearance.is_match(&html),
            format!("{shell} loads identity/theme.js without data-suite-appearance"),
        );
        checks.check(
            boot_script.is_match(&html),
            format!("{shell} does not call GBThemeState.boot()"),
        );
    }

    let t = boot(BTreeMap::new(), true, "/default")?;
    verify(&t, &mut checks, "light", "default", "osDark default");
    let t = boot(entries(&[("gb-theme", "default")]), true, "/default")?;
    verify(&t, &mut checks, "light", "default", "legacy default");
    let t = boot(entries(&[("gb-theme", "aurora")]), true, "/default")?;
    verify(&t, &mut checks, "light", "aurora", "legacy aurora");
    let t = boot(entries(&[("gb-theme", "dark")]), false, "/default")?;
    verify(&t, &mut checks, "dark", "carbon", "legacy dark");
    let t = boot(
        entries(&[(STORAGE_KEY, &stored("dark", "high-contrast"))]),
        false,
        "/default",
    )?;
    verify(&t, &mut checks, "dark", "high-contrast", "stored state");

    let migrated = boot(
        entries(&[("gb-theme-data-example", "{\"theme_base\":\"nord\"}")]),
        false,
        "/bot/example",
    )?;
    verify(&migrated, &mut checks, "light", "nord", "migrated");
    let migrated_json = migrated
        .storage
        .get(STORAGE_KEY)
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok());
    checks.check(
        migrated_json
            .as_ref()
            .and_then(|value| value.get("version"))
            .and_then(Value::as_u64)
            == Some(1),
        "migration did not write version 1",
    );

    let mut system = boot(
        entries(&[(STORAGE_KEY, &stored("system", "aurora"))]),
        false,
        "/default",
    )?;
    checks.check(system.media_listeners == 1, "system media listener count");
    verify(&system, &mut checks, "light", "aurora", "system light");
    system.flip()?;
    verify(&system, &mut checks, "dark", "aurora", "system flip dark");
    system.flip()?;
    verify(&system, &mut checks, "light", "aurora", "system flip light");

    let preview_input = Input::Choice(Choice {
        scheme: "dark".to_string(),
        accent: "high-contrast".to_string(),
        custom: None,
    });
    checks.check(
        system.preview(&preview_input)?.is_none(),
        "preview should wait for stylesheet load",
    );
    verify(&system, &mut checks, "light", "aurora", "preview pending");
    let preview_result = system.trigger_last_link(true)?;
    checks.check(preview_result == Some(true), "preview load resolves true");
    verify(&system, &mut checks, "dark", "high-contrast", "preview loaded");
    checks.check(
        system.storage.get(STORAGE_KEY).map(String::as_str)
            == Some(stored("system", "aurora").as_str()),
        "preview changed stored appearance",
    );

    checks.check(
        system.cancel()?.is_none(),
        "cancel should wait for stylesheet restore",
    );
    let cancel_result = system.trigger_last_link(true)?;
    checks.check(cancel_result == Some(true), "cancel resolves true");
    checks.check(
        system.draft.is_none()
            && system.saved.scheme.as_str() == "system"
            && system.saved.accent.as_str() == "aurora",
        "cancel did not restore saved state",
    );
    verify(&system, &mut checks, "light", "aurora", "cancel restored");

    system.storage_event(&stored("dark", "aurora"))?;
    verify(&system, &mut checks, "dark", "aurora", "storage event");

    let reset_result = system.reset()?;
    checks.check(reset_result == Some(true), "reset resolves true");
    verify(&system, &mut checks, "light", "default", "reset");

    let failure = system.set(&Input::Legacy("nord".to_string()))?;
    checks.check(failure.is_none(), "set nord should wait for stylesheet");
    let failure_result = system.trigger_last_link(false)?;
    checks.check(failure_result == Some(false), "set error resolves false");
    verify(&system, &mut checks, "light", "default", "failed set");
    let accent = system
        .storage
        .get(STORAGE_KEY)
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|value| value.get("accent").and_then(Value::as_str).map(str::to_string));
    checks.check(accent.as_deref() == Some("default"), "failed set changed stored accent");

    checks.finish("issue_3656_theme_state")
}
