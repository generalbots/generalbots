//! Status, apply and uninstall cleanup for desktop file associations.

use serde::{Deserialize, Serialize};

use super::catalog::{format_for_ext, normalize_ext, target_desktop_id, Format, Manifest, SavedDefault};
use super::runner::Runner;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FormatStatus {
    pub extension: String,
    pub mime: String,
    pub target: String,
    pub capability: String,
    pub available: bool,
    pub ours: bool,
    pub state: String,
    pub current_handler: Option<String>,
    pub reason: Option<String>,
}

pub fn status_with<R: Runner>(runner: &R, formats: &[Format]) -> Vec<FormatStatus> {
    let mut out = Vec::new();
    for row in formats {
        let desktop_id = target_desktop_id(row.target);
        let mut status = FormatStatus {
            extension: row.ext.to_string(),
            mime: row.mime.to_string(),
            target: row.target.to_string(),
            capability: row.capability.to_string(),
            available: row.available,
            ours: false,
            state: "unknown".to_string(),
            current_handler: None,
            reason: row.reason.map(str::to_string),
        };
        if !row.available {
            status.state = "unavailable".to_string();
            out.push(status);
            continue;
        }
        if !runner.available() {
            status.reason = Some(runner.unavailable_reason());
            out.push(status);
            continue;
        }
        match runner.query_format(row) {
            Ok(Some(current)) => {
                status.ours = current == desktop_id;
                status.state = if status.ours { "default" } else { "other" }.to_string();
                status.current_handler = Some(current);
            }
            Ok(None) => {
                status.state = "none".to_string();
            }
            Err(error) => {
                status.state = "unknown".to_string();
                status.reason = Some(error);
            }
        }
        out.push(status);
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyResult {
    pub extension: String,
    pub status: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyOutcome {
    pub results: Vec<ApplyResult>,
    pub summary: String,
}

/// Apply explicit additions and removals. Partial success is reported per
/// extension; the manifest is updated only after the OS call succeeded (or was
/// handed to explicit OS consent) so a failed step can be retried.
pub fn apply_with<R: Runner>(
    runner: &R,
    manifest: &mut Manifest,
    add: &[String],
    remove: &[String],
) -> ApplyOutcome {
    let mut results = Vec::new();
    if !runner.available() {
        for ext in add.iter().chain(remove.iter()) {
            results.push(ApplyResult {
                extension: normalize_ext(ext),
                status: "restricted".to_string(),
                reason: Some(runner.unavailable_reason()),
            });
        }
        return summarize(results);
    }
    let consent = runner.requires_consent();
    let consent_reason = runner.consent_message();
    let mut consent_requested = false;

    let mut seen_add = std::collections::BTreeSet::new();
    for raw in add {
        let ext = normalize_ext(raw);
        if !seen_add.insert(ext.clone()) {
            continue;
        }
        let Some(row) = format_for_ext(&ext) else {
            results.push(ApplyResult {
                extension: ext,
                status: "failed".to_string(),
                reason: Some("Unknown file extension".to_string()),
            });
            continue;
        };
        if !row.available {
            results.push(ApplyResult {
                extension: ext,
                status: "restricted".to_string(),
                reason: row.reason.map(str::to_string),
            });
            continue;
        }
        let desktop_id = target_desktop_id(row.target);
        match runner.query_format(row) {
            Ok(current) => {
                if current.as_deref() == Some(desktop_id.as_str()) {
                    results.push(ApplyResult {
                        extension: ext,
                        status: "applied".to_string(),
                        reason: None,
                    });
                    continue;
                }
                let previous = current.filter(|value| value != &desktop_id);
                if consent {
                    if !runner.handler_exists(&desktop_id) {
                        results.push(ApplyResult {
                            extension: ext,
                            status: "failed".to_string(),
                            reason: Some(
                                "General Bots is not registered as an Open With handler yet; run the installer or repair registration."
                                    .to_string(),
                            ),
                        });
                        continue;
                    }
                    manifest.defaults.insert(
                        ext.clone(),
                        SavedDefault { previous },
                    );
                    consent_requested = true;
                    results.push(ApplyResult {
                        extension: ext,
                        status: "pending".to_string(),
                        reason: consent_reason.clone(),
                    });
                    continue;
                }
                match runner.set_format(row, &desktop_id) {
                    Ok(()) => {
                        manifest.defaults.insert(
                            ext.clone(),
                            SavedDefault { previous },
                        );
                        results.push(ApplyResult {
                            extension: ext,
                            status: "applied".to_string(),
                            reason: None,
                        });
                    }
                    Err(error) => {
                        results.push(ApplyResult {
                            extension: ext,
                            status: "failed".to_string(),
                            reason: Some(error),
                        });
                    }
                }
            }
            Err(error) => {
                results.push(ApplyResult {
                    extension: ext,
                    status: "failed".to_string(),
                    reason: Some(error),
                });
            }
        }
    }

    let mut seen_remove = std::collections::BTreeSet::new();
    for raw in remove {
        let ext = normalize_ext(raw);
        if !seen_remove.insert(ext.clone()) {
            continue;
        }
        let Some(row) = format_for_ext(&ext) else {
            results.push(ApplyResult {
                extension: ext,
                status: "failed".to_string(),
                reason: Some("Unknown file extension".to_string()),
            });
            continue;
        };
        let desktop_id = target_desktop_id(row.target);
        match runner.query_format(row) {
            Ok(Some(current)) if current == desktop_id => {
                let previous = manifest
                    .defaults
                    .get(&ext)
                    .and_then(|saved| saved.previous.clone())
                    .filter(|candidate| candidate != &desktop_id && runner.handler_exists(candidate));
                if consent {
                    // Keep the saved prior handler until the OS chooser lands.
                    consent_requested = true;
                    results.push(ApplyResult {
                        extension: ext,
                        status: "pending".to_string(),
                        reason: consent_reason.clone(),
                    });
                    continue;
                }
                let outcome = if let Some(prior) = previous {
                    runner
                        .set_format(row, &prior)
                        .map(|()| "restored".to_string())
                } else {
                    runner
                        .clear_format(row, &desktop_id)
                        .map(|()| "removed".to_string())
                };
                match outcome {
                    Ok(status) => {
                        manifest.defaults.remove(&ext);
                        results.push(ApplyResult {
                            extension: ext,
                            status,
                            reason: None,
                        });
                    }
                    Err(error) => {
                        results.push(ApplyResult {
                            extension: ext,
                            status: "failed".to_string(),
                            reason: Some(error),
                        });
                    }
                }
            }
            Ok(_) => {
                // The user picked another default after us: leave it alone.
                manifest.defaults.remove(&ext);
                results.push(ApplyResult {
                    extension: ext,
                    status: "skipped".to_string(),
                    reason: Some("A newer user choice is still active".to_string()),
                });
            }
            Err(error) => {
                results.push(ApplyResult {
                    extension: ext,
                    status: "failed".to_string(),
                    reason: Some(error),
                });
            }
        }
    }
    if consent_requested {
        if let Err(error) = runner.open_settings() {
            if let Some(last) = results.iter_mut().find(|row| row.status == "pending") {
                last.reason = Some(error);
            }
        }
    }
    summarize(results)
}

fn summarize(results: Vec<ApplyResult>) -> ApplyOutcome {
    let mut ok = 0usize;
    let mut failed = 0usize;
    let mut pending = 0usize;
    let mut skipped = 0usize;
    for row in &results {
        match row.status.as_str() {
            "applied" | "removed" | "restored" => ok += 1,
            "pending" => pending += 1,
            "skipped" => skipped += 1,
            _ => failed += 1,
        }
    }
    let summary = if results.is_empty() {
        "No association changes were requested.".to_string()
    } else if failed == 0 && pending == 0 && skipped == 0 {
        format!("{ok} file association(s) updated.")
    } else {
        format!("{ok} applied, {pending} pending, {failed} failed, {skipped} left unchanged.")
    };
    ApplyOutcome { results, summary }
}

/// Uninstall cleanup: only clear or restore entries General Bots still owns.
pub fn restore_owned_defaults<R: Runner>(runner: &R, manifest: &mut Manifest) -> ApplyOutcome {
    let mut results = Vec::new();
    if !runner.available() {
        return summarize(results);
    }
    let consent = runner.requires_consent();
    let consent_reason = runner.consent_message();
    let keys: Vec<String> = manifest.defaults.keys().cloned().collect();
    for ext in keys {
        let Some(row) = format_for_ext(&ext) else {
            manifest.defaults.remove(&ext);
            continue;
        };
        let desktop_id = target_desktop_id(row.target);
        match runner.query_format(row) {
            Ok(Some(current)) if current == desktop_id => {
                if consent {
                    results.push(ApplyResult {
                        extension: ext,
                        status: "pending".to_string(),
                        reason: consent_reason.clone(),
                    });
                    continue;
                }
                let previous = manifest
                    .defaults
                    .get(&ext)
                    .and_then(|saved| saved.previous.clone())
                    .filter(|candidate| candidate != &desktop_id && runner.handler_exists(candidate));
                let outcome = if let Some(prior) = previous {
                    runner
                        .set_format(row, &prior)
                        .map(|()| "restored".to_string())
                } else {
                    runner
                        .clear_format(row, &desktop_id)
                        .map(|()| "removed".to_string())
                };
                match outcome {
                    Ok(status) => {
                        manifest.defaults.remove(&ext);
                        results.push(ApplyResult {
                            extension: ext,
                            status,
                            reason: None,
                        });
                    }
                    Err(error) => {
                        results.push(ApplyResult {
                            extension: ext,
                            status: "failed".to_string(),
                            reason: Some(error),
                        });
                    }
                }
            }
            Ok(_) => {
                manifest.defaults.remove(&ext);
            }
            Err(error) => {
                results.push(ApplyResult {
                    extension: ext,
                    status: "failed".to_string(),
                    reason: Some(error),
                });
            }
        }
    }
    summarize(results)
}
