use super::common::{read_repo, regex, Checks};
use super::mobile_contracts::{command_definitions, mapping_of, mobile_contracts, server_registry_ids, window_registry_ids, DESKTOP_ONLY_IDS, EXPECTED_APPS};
use std::collections::BTreeSet;

pub fn check() -> Result<(), String> {
    let mut checks = Checks::new();
    let server_ids = server_registry_ids()?;
    let (window_ids, window_parseable) = window_registry_ids()?;
    checks.check(window_parseable, "window-manager APPS_REGISTRY is parseable");
    let server_set: BTreeSet<String> = server_ids.iter().cloned().collect();
    let window_set: BTreeSet<String> = window_ids.iter().cloned().collect();

    checks.check(
        server_ids.len() == EXPECTED_APPS,
        format!("server registry has {EXPECTED_APPS} apps (found {})", server_ids.len()),
    );
    checks.check(
        window_ids.len() == EXPECTED_APPS,
        format!("window manager has {EXPECTED_APPS} apps (found {})", window_ids.len()),
    );
    checks.check(
        server_set.len() == server_ids.len(),
        "server registry ids are unique",
    );
    checks.check(
        window_set.len() == window_ids.len(),
        "window-manager ids are unique",
    );
    let server_only: Vec<String> = server_set
        .iter()
        .filter(|id| !window_set.contains(*id))
        .cloned()
        .collect();
    let window_only: Vec<String> = window_set
        .iter()
        .filter(|id| !server_set.contains(*id))
        .cloned()
        .collect();
    checks.check(
        server_only.is_empty(),
        format!("no server app is missing from the window manager: {}", server_only.join(", ")),
    );
    checks.check(
        window_only.is_empty(),
        format!("no window-manager app is missing from the server: {}", window_only.join(", ")),
    );

    let contracts = mobile_contracts()?;
    let contract_ids: Vec<String> = contracts.keys().cloned().collect();
    let contract_set: BTreeSet<String> = contract_ids.iter().cloned().collect();
    checks.check(
        contract_ids.len() == EXPECTED_APPS,
        format!("mobile contract covers {EXPECTED_APPS} apps (found {})", contract_ids.len()),
    );
    checks.check(
        contract_set.len() == contract_ids.len(),
        "mobile contract ids are unique",
    );
    let missing: Vec<String> = server_set
        .iter()
        .filter(|id| !contract_set.contains(*id))
        .cloned()
        .collect();
    let extra: Vec<String> = contract_set
        .iter()
        .filter(|id| !server_set.contains(*id))
        .cloned()
        .collect();
    checks.check(
        missing.is_empty(),
        format!("every registry app has a mobile contract: {}", missing.join(", ")),
    );
    checks.check(
        extra.is_empty(),
        format!("the mobile contract names only registry apps: {}", extra.join(", ")),
    );

    let hover_re = regex(r"(?i)\bhover\b")?;
    let tap_re = regex(r"(?i)\btap\b")?;
    let reason_re = regex(
        r"(?i)\b(hide|hidden|disable|disabled|no touch|not available|cannot|unsupported|no equivalent)\b",
    )?;
    let mut alternative_count = 0usize;
    let mut disabled_count = 0usize;
    let mut desktop_only_count = 0usize;

    for app in &server_ids {
        let entry = match contracts.get(app) {
            Some(value) => value,
            None => continue,
        };
        let primary = entry
            .primary
            .as_deref()
            .map(str::trim)
            .unwrap_or("");
        checks.check(
            primary.chars().count() >= 20,
            format!(
                "mobile.{app} declares a usable primary task ({})",
                primary.chars().count()
            ),
        );
        let declared = match &entry.desktop_only {
            Some(value) => value,
            None => {
                checks.check(false, format!("mobile.{app} declares desktop_only as an array"));
                continue;
            }
        };
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut tokens: Vec<String> = Vec::new();
        for token in declared {
            checks.check(
                DESKTOP_ONLY_IDS.contains(&token.as_str()),
                format!("mobile.{app} uses a known desktop-only id: {token}"),
            );
            if seen.contains(token) {
                checks.check(false, format!("mobile.{app} repeats desktop-only id {token}"));
                continue;
            }
            seen.insert(token.clone());
            tokens.push(token.clone());
        }
        desktop_only_count += tokens.len();

        if tokens.is_empty() {
            let reason = entry
                .no_desktop_only_reason
                .as_deref()
                .unwrap_or("")
                .trim();
            checks.check(
                reason.chars().count() >= 20,
                format!("mobile.{app} explains why it has no desktop-only interaction"),
            );
            continue;
        }
        checks.check(
            entry.no_desktop_only_reason.is_none(),
            format!("mobile.{app} does not claim both no desktop-only interaction and a list"),
        );

        let alternatives = mapping_of(&entry.touch_alternative, "touch_alternative", app, &mut checks);
        let disabled = mapping_of(&entry.disabled_reason, "disabled_reason", app, &mut checks);
        for id in alternatives.keys() {
            checks.check(
                seen.contains(id),
                format!("mobile.{app} touch_alternative names a declared id: {id}"),
            );
        }
        for id in disabled.keys() {
            checks.check(
                seen.contains(id),
                format!("mobile.{app} disabled_reason names a declared id: {id}"),
            );
        }
        for token in &tokens {
            let has_alternative = alternatives.contains_key(token);
            let has_reason = disabled.contains_key(token);
            checks.check(
                has_alternative != has_reason,
                format!(
                    "mobile.{app} {token} has exactly one handling: {}",
                    if has_alternative {
                        "both alternative and reason"
                    } else {
                        "neither alternative nor reason"
                    }
                ),
            );
            if let Some(text) = alternatives.get(token) {
                let text = text.trim();
                alternative_count += 1;
                checks.check(
                    text.chars().count() >= 20 && text != token.as_str(),
                    format!(
                        "mobile.{app} {token} touch alternative is a real tap path: {text}"
                    ),
                );
                checks.check(
                    !hover_re.is_match(text) || tap_re.is_match(text),
                    format!("mobile.{app} {token} alternative does not depend on hover: {text}"),
                );
            }
            if let Some(text) = disabled.get(token) {
                let text = text.trim();
                disabled_count += 1;
                checks.check(
                    text.chars().count() >= 30,
                    format!("mobile.{app} {token} disabled reason explains the omission: {text}"),
                );
                checks.check(
                    reason_re.is_match(text),
                    format!("mobile.{app} {token} disabled reason says what happens: {text}"),
                );
            }
        }
    }

    if let Some(entry) = contracts.get("handoff") {
        let primary = entry.primary.as_deref().unwrap_or("").to_ascii_lowercase();
        checks.check(
            primary.contains("queue")
                && primary.contains("transfer")
                && !primary.contains("reporting range")
                && !primary.contains("transfer trends"),
            "mobile.handoff primary names queue triage and transfer, not reporting trends",
        );
    }

    checks.check(
        alternative_count >= 60,
        format!("most desktop-only interactions have a tap path ({alternative_count})"),
    );
    checks.check(
        disabled_count >= 1,
        format!("at least one desktop-only interaction is explicitly disabled ({disabled_count})"),
    );
    checks.check(
        desktop_only_count >= EXPECTED_APPS,
        format!("the contract covers at least one desktop-only interaction per app on average ({desktop_only_count})"),
    );

    let commands = command_definitions()?;
    checks.check(
        commands.len() >= EXPECTED_APPS,
        format!("parsed the per-app command registry ({})", commands.len()),
    );
    for app in commands.iter().map(|command| &command.app).collect::<BTreeSet<_>>() {
        checks.check(
            server_set.contains(app),
            format!("command registry names a registry app: {app}"),
        );
    }
    let empty_tokens: Vec<String> = Vec::new();
    let desktop_re = regex(r"(?i)\b(remote-desktop|desktop|keyboard shortcuts)\b")?;
    let drag_re = regex(r"(?i)\bdrag(?:-and-drop)?\b")?;
    for command in &commands {
        let tokens = match contracts.get(&command.app).and_then(|entry| entry.desktop_only.as_ref()) {
            Some(value) => value.as_slice(),
            None => empty_tokens.as_slice(),
        };
        if command.app == "desktop" {
            checks.check(
                tokens
                    .iter()
                    .any(|token| token.as_str() == "desktop-shortcut" || token.as_str() == "desktop-command"),
                format!("{} is covered as a desktop-only command", command.name),
            );
            let reasons = contracts
                .get("desktop")
                .map(|entry| entry.disabled_reason.join(" "))
                .unwrap_or_default();
            checks.check(
                desktop_re.is_match(&reasons),
                format!(
                    "{} has an explicit disabled reason for touch: {}",
                    command.name,
                    if reasons.is_empty() { "none" } else { reasons.as_str() }
                ),
            );
        }
        if drag_re.is_match(&command.summary) {
            checks.check(
                tokens.iter().any(|token| token.as_str() == "drag-only"),
                format!("{} drag interaction has a touch contract", command.name),
            );
        }
        if hover_re.is_match(&command.summary) {
            checks.check(
                tokens.iter().any(|token| token.as_str() == "hover-only"),
                format!("{} hover interaction has a touch contract", command.name),
            );
        }
    }

    let mut used: BTreeSet<String> = BTreeSet::new();
    for contract in contracts.values() {
        if let Some(tokens) = &contract.desktop_only {
            for token in tokens {
                used.insert(token.clone());
            }
        }
    }
    let unused: Vec<&str> = DESKTOP_ONLY_IDS
        .iter()
        .copied()
        .filter(|token| !used.contains(*token))
        .collect();
    checks.check(
        unused.is_empty(),
        format!("every desktop-only id is exercised by an app: {}", unused.join(", ")),
    );

    let command_registry = read_repo("botui/ui/suite/js/command-registry.js")?;
    checks.check(
        command_registry.contains("data-gb-desktop-only"),
        "runtime mobile policy recognizes desktop-only commands",
    );
    checks.check(
        command_registry.contains("data-gb-mobile-alternative")
            && command_registry.contains("data-gb-mobile-disabled-reason"),
        "runtime mobile policy requires an alternative or disabled reason",
    );

    checks.finish("issue_3753_mobile_command_audit")
}
