//! Rust port of scripts/tests/test_check_recovered_content.py.

use super::*;
use serde_json::{json, Value};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn mutated<F: FnOnce(&mut Value)>(mutator: F) -> EvalResult {
    let mut record = sample_manifest();
    mutator(&mut record);
    evaluate(&record)
}

fn assert_finding<F: FnOnce(&mut Value)>(mutator: F, needle: &str) {
    let result = mutated(mutator);
    assert!(!result.passed);
    assert!(
        result.findings.iter().any(|finding| finding.contains(needle)),
        "expected {needle:?} in {:?}",
        result.findings
    );
}

fn items_path(extra: &[Seg]) -> Vec<Seg> {
    let mut path = vec![Seg::K("items")];
    path.extend_from_slice(extra);
    path
}

fn temp_path(name: &str) -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let serial = NEXT.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    env::temp_dir().join(format!(
        "suite-tools-recovered-{name}-{}-{serial}-{stamp}",
        std::process::id()
    ))
}

#[test]
fn clean_checkpoint_passes_every_kind_and_both_attachments() {
    let result = evaluate(&sample_manifest());
    assert!(result.passed, "{:?}", result.findings);
    assert_eq!(result.counts.items, 5);
    assert_eq!(result.counts.attachments, 2);
    assert_eq!(
        result.counts.kinds,
        vec![
            "docs".to_string(),
            "mail".to_string(),
            "project".to_string(),
            "sheet".to_string(),
            "slides".to_string()
        ]
    );
    assert!(result.items.iter().all(|item| item.passed));
}

#[test]
fn report_is_pass_and_never_prints_none() {
    let report = render_report(&evaluate(&sample_manifest()));
    assert!(report.contains("**PASS**"));
    assert!(!report.contains("None"));
    assert!(report.contains("Every required classification"));
}

#[test]
fn failure_report_keeps_every_finding_visible() {
    let result = mutated(|record| {
        remove_key_at(
            record,
            &[Seg::K("items"), Seg::I(0), Seg::K("restored")],
            "classification",
        );
    });
    let report = render_report(&result);
    assert!(report.contains("**FAIL**"));
    assert!(report.contains("classification is missing"));
    assert!(report.contains("no default is inferred"));
}

#[test]
fn missing_restored_classification_fails_honestly() {
    assert_finding(
        |record| {
            remove_key_at(
                record,
                &[Seg::K("items"), Seg::I(0), Seg::K("restored")],
                "classification",
            );
        },
        "classification is missing",
    );
}

#[test]
fn missing_checkpoint_classification_also_fails() {
    assert_finding(
        |record| {
            remove_key_at(
                record,
                &[Seg::K("items"), Seg::I(0), Seg::K("checkpoint")],
                "classification",
            );
        },
        "checkpoint `",
    );
}

#[test]
fn missing_checkpoint_field_fails_on_every_surface() {
    assert_finding(
        |record| {
            for surface in ["checkpoint", "restored", "export"] {
                remove_key_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(0),
                        Seg::K(match surface {
                            "checkpoint" => "checkpoint",
                            "restored" => "restored",
                            _ => "export",
                        }),
                        Seg::K("source"),
                    ],
                    "model_id",
                );
            }
        },
        "source.model_id is missing",
    );
}

#[test]
fn missing_attachment_hash_fails_even_when_both_copies_omit_it() {
    assert_finding(
        |record| {
            for surface in ["checkpoint", "restored", "export"] {
                let key = match surface {
                    "checkpoint" => "checkpoint",
                    "restored" => "restored",
                    _ => "export",
                };
                remove_key_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(4),
                        Seg::K(key),
                        Seg::K("metadata"),
                        Seg::K("attachments"),
                        Seg::I(0),
                    ],
                    "download_sha256",
                );
            }
        },
        "download_sha256 is missing",
    );
}

#[test]
fn missing_docs_table_manifest_fails() {
    assert_finding(
        |record| {
            remove_key_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                ],
                "tables",
            );
        },
        "metadata.tables is missing",
    );
}

#[test]
fn missing_export_fidelity_fails() {
    assert_finding(
        |record| {
            remove_key_at(
                record,
                &[Seg::K("items"), Seg::I(0), Seg::K("export")],
                "fidelity",
            );
        },
        "fidelity is missing",
    );
}

#[test]
fn missing_kind_fails_a_complete_checkpoint() {
    assert_finding(
        |record| {
            if let Some(Value::Array(items)) =
                get_path_mut(record, &[Seg::K("items")])
            {
                items.retain(|item| {
                    !matches!(
                        get(item, "kind"),
                        Some(Value::String(kind)) if kind == "project"
                    )
                });
            }
        },
        "required kind `project` is missing",
    );
}

#[test]
fn empty_checkpoint_fails() {
    assert_finding(
        |record| set_at(record, &[Seg::K("items")], json!([])),
        "items must be a non-empty list",
    );
}

#[test]
fn unknown_schema_fails() {
    assert_finding(
        |record| set_at(record, &[Seg::K("schema")], json!("other")),
        "schema is",
    );
}

#[test]
fn restored_checksum_change_fails() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("integrity"),
                    Seg::K("sha256"),
                ],
                json!(digest("tampered")),
            )
        },
        "integrity.sha256 differs",
    );
}

#[test]
fn older_restored_revision_is_explicitly_stale() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[Seg::K("items"), Seg::I(0), Seg::K("restored"), Seg::K("revision")],
                json!(6),
            )
        },
        "stale content",
    );
}

#[test]
fn explorer_file_identity_must_survive() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("location"),
                    Seg::K("file_id"),
                ],
                json!("other-file"),
            )
        },
        "location.file_id differs",
    );
}

#[test]
fn docs_rendered_status_must_agree_with_original_status() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("rendered_status"),
                ],
                json!("degraded"),
            )
        },
        "disagrees with original-file status",
    );
}

#[test]
fn docs_paragraph_change_fails() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("paragraphs"),
                    Seg::I(0),
                ],
                json!(digest("other")),
            )
        },
        "metadata.paragraphs[0] differs",
    );
}

#[test]
fn sheet_two_tabs_formula_value_and_import_identity_are_required() {
    let cases: Vec<(Box<dyn FnOnce(&mut Value)>, &str)> = vec![
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(1),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("tabs"),
                    ],
                    json!(["Summary"]),
                )
            }),
            "metadata.tabs has 1",
        ),
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(1),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("cross_sheet_formula"),
                    ],
                    json!("=0"),
                )
            }),
            "metadata.cross_sheet_formula differs",
        ),
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(1),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("calculated_value"),
                    ],
                    json!(0),
                )
            }),
            "metadata.calculated_value differs",
        ),
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(1),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("import_identity"),
                        Seg::K("source_sha256"),
                    ],
                    json!(digest("other")),
                )
            }),
            "metadata.import_identity.source_sha256 differs",
        ),
    ];
    for (mutator, needle) in cases {
        assert_finding(mutator, needle);
    }
}

#[test]
fn slides_title_notes_media_and_package_association_survive() {
    let cases: Vec<(Box<dyn FnOnce(&mut Value)>, &str)> = vec![
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(2),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("title"),
                    ],
                    json!("Other"),
                )
            }),
            "metadata.title differs",
        ),
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(2),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("notes"),
                        Seg::I(0),
                    ],
                    json!(digest("other")),
                )
            }),
            "metadata.notes[0] differs",
        ),
        (
            Box::new(|record| {
                pop_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(2),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("media"),
                    ],
                )
            }),
            "metadata.media has 0",
        ),
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(2),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("package_association"),
                        Seg::K("package_sha256"),
                    ],
                    json!(digest("other")),
                )
            }),
            "metadata.package_association.package_sha256 differs",
        ),
    ];
    for (mutator, needle) in cases {
        assert_finding(mutator, needle);
    }
}

#[test]
fn project_keeps_task_ids_hierarchy_progress_dependencies_and_assignments() {
    let cases: Vec<(Box<dyn FnOnce(&mut Value)>, &str)> = vec![
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(3),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("tasks"),
                        Seg::I(1),
                        Seg::K("task_id"),
                    ],
                    json!("other"),
                )
            }),
            "metadata.tasks[1].task_id differs",
        ),
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(3),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("tasks"),
                        Seg::I(1),
                        Seg::K("parent_id"),
                    ],
                    Value::Null,
                )
            }),
            "metadata.tasks[1].parent_id differs",
        ),
        (
            Box::new(|record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(3),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("tasks"),
                        Seg::I(1),
                        Seg::K("percent_complete"),
                    ],
                    json!(0),
                )
            }),
            "metadata.tasks[1].percent_complete differs",
        ),
        (
            Box::new(|record| {
                pop_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(3),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("tasks"),
                        Seg::I(1),
                        Seg::K("dependencies"),
                    ],
                )
            }),
            "metadata.tasks[1].dependencies has 0",
        ),
        (
            Box::new(|record| {
                pop_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(3),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("tasks"),
                        Seg::I(1),
                        Seg::K("assignments"),
                    ],
                )
            }),
            "metadata.tasks[1].assignments has 0",
        ),
    ];
    for (mutator, needle) in cases {
        assert_finding(mutator, needle);
    }
}

#[test]
fn mail_checks_each_attachment_hash_independently() {
    for index in 0..2usize {
        assert_finding(
            |record| {
                set_at(
                    record,
                    &[
                        Seg::K("items"),
                        Seg::I(4),
                        Seg::K("restored"),
                        Seg::K("metadata"),
                        Seg::K("attachments"),
                        Seg::I(index),
                        Seg::K("sha256"),
                    ],
                    json!(digest(&format!("other-{index}"))),
                );
            },
            &format!("metadata.attachments[{index}].sha256 differs"),
        );
    }
}

#[test]
fn mail_records_both_original_and_download_hashes() {
    let record = sample_manifest();
    let attachments = get_path(
        &record,
        &[
            Seg::K("items"),
            Seg::I(4),
            Seg::K("checkpoint"),
            Seg::K("metadata"),
            Seg::K("attachments"),
        ],
    )
    .and_then(Value::as_array)
    .cloned()
    .unwrap_or_default();
    assert_eq!(attachments.len(), 2);
    for attachment in &attachments {
        assert!(get(attachment, "sha256").map_or(false, is_sha));
        assert!(get(attachment, "download_sha256").map_or(false, is_sha));
    }
}

#[test]
fn mail_must_not_send_during_restore() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(4),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("sent"),
                ],
                json!(true),
            )
        },
        "was sent during restore",
    );
}

#[test]
fn export_must_be_labeled_preserved() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[Seg::K("items"), Seg::I(0), Seg::K("export"), Seg::K("fidelity")],
                json!("degraded"),
            )
        },
        "not `preserved`",
    );
}

#[test]
fn restored_classification_downgrade_is_a_leak() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(0),
                    Seg::K("restored"),
                    Seg::K("classification"),
                ],
                json!("public"),
            )
        },
        "classification downgraded",
    );
}

#[test]
fn export_classification_downgrade_is_a_leak() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(2),
                    Seg::K("export"),
                    Seg::K("classification"),
                ],
                json!("internal"),
            )
        },
        "classification downgraded",
    );
}

#[test]
fn classification_upgrade_is_still_not_exact_preservation() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(1),
                    Seg::K("restored"),
                    Seg::K("classification"),
                ],
                json!("restricted"),
            )
        },
        "exact preservation is required",
    );
}

#[test]
fn attachment_classification_downgrade_is_a_leak() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(4),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("attachments"),
                    Seg::I(0),
                    Seg::K("classification"),
                ],
                json!("public"),
            )
        },
        "attachment `attachment-1` classification downgraded",
    );
}

#[test]
fn unexpected_attachment_is_a_possible_scope_leak() {
    assert_finding(
        |record| {
            push_at(
                record,
                &[
                    Seg::K("items"),
                    Seg::I(4),
                    Seg::K("restored"),
                    Seg::K("metadata"),
                    Seg::K("attachments"),
                ],
                json!({
                    "id": "attachment-3",
                    "filename": "extra",
                    "mime": "text/plain",
                    "size": 1,
                    "sha256": digest("extra"),
                    "download_sha256": digest("extra"),
                    "classification": "restricted",
                }),
            );
        },
        "unexpected attachment",
    );
}

#[test]
fn restore_from_another_checkpoint_is_rejected() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[Seg::K("restore"), Seg::K("source_checkpoint_id")],
                json!("other-checkpoint"),
            )
        },
        "stale or mixed checkpoint",
    );
}

#[test]
fn delivery_enabled_is_rejected() {
    assert_finding(
        |record| {
            set_at(
                record,
                &[Seg::K("restore"), Seg::K("delivery_disabled")],
                json!(false),
            )
        },
        "delivery_disabled must be true",
    );
}

#[test]
fn duplicate_item_id_is_rejected() {
    assert_finding(
        |record| {
            let first_id = get_path(
                record,
                &[Seg::K("items"), Seg::I(0), Seg::K("id")],
            )
            .cloned();
            if let Some(id) = first_id {
                set_at(
                    record,
                    &[Seg::K("items"), Seg::I(1), Seg::K("id")],
                    id,
                );
            }
        },
        "is duplicated",
    );
}

#[test]
fn self_test_mode_passes() {
    let code = run_cli(&["--self-test".to_string()]);
    assert_eq!(code, 0);
}

#[test]
fn cli_passes_and_writes_both_reports() {
    let root = temp_path("cli-pass");
    if fs::create_dir_all(&root).is_err() {
        return;
    }
    let manifest = root.join("record.json");
    let report = root.join("report.md");
    let result = root.join("result.json");
    let write_ok = serde_json::to_string(&sample_manifest())
        .ok()
        .and_then(|text| fs::write(&manifest, text).ok())
        .is_some();
    assert!(write_ok);
    let code = run_cli(&[
        "--manifest".to_string(),
        manifest.to_string_lossy().into_owned(),
        "--report".to_string(),
        report.to_string_lossy().into_owned(),
        "--json".to_string(),
        result.to_string_lossy().into_owned(),
    ]);
    assert_eq!(code, 0);
    let report_text = fs::read_to_string(&report).unwrap_or_default();
    assert!(report_text.contains("**PASS**"));
    let payload: Value = fs::read_to_string(&result)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(Value::Null);
    assert_eq!(payload["passed"], json!(true));
    assert_eq!(payload["counts"]["items"], json!(5));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn cli_fails_closed_on_a_changed_hash() {
    let root = temp_path("cli-fail");
    if fs::create_dir_all(&root).is_err() {
        return;
    }
    let manifest = root.join("record.json");
    let mut record = sample_manifest();
    set_at(
        &mut record,
        &[
            Seg::K("items"),
            Seg::I(0),
            Seg::K("restored"),
            Seg::K("integrity"),
            Seg::K("sha256"),
        ],
        json!(digest("tampered")),
    );
    let write_ok = serde_json::to_string(&record)
        .ok()
        .and_then(|text| fs::write(&manifest, text).ok())
        .is_some();
    assert!(write_ok);
    let code = run_cli(&[
        "--manifest".to_string(),
        manifest.to_string_lossy().into_owned(),
    ]);
    assert_eq!(code, 1);
    let _ = fs::remove_dir_all(root);
}

#[test]
fn cli_rejects_unreadable_or_invalid_input() {
    let root = temp_path("cli-invalid");
    if fs::create_dir_all(&root).is_err() {
        return;
    }
    let missing = root.join("missing.json");
    let broken = root.join("broken.json");
    let _ = fs::write(&broken, "{not json");
    for path in [missing, broken] {
        let code = run_cli(&[
            "--manifest".to_string(),
            path.to_string_lossy().into_owned(),
        ]);
        assert_eq!(code, 2);
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn internal_path_helpers_are_reachable() {
    let record = sample_manifest();
    assert!(get_path(&record, &[Seg::K("schema")]).is_some());
    assert_eq!(digest("abc"), format!("sha256:{}", sha256_hex(b"abc")));
    assert!(sha256_hex(b"abc").starts_with("ba7816bf"));
    assert!(!items_path(&[Seg::K("id")]).is_empty());
    assert!(parse_args(&[]).is_ok());
}
