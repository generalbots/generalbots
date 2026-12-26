use super::catalog::{
    catalog, default_groups, normalize_groups, ASSET_KINDS, SUPPORTED_LOCALES, TEMPLATE_ORDER,
};
use super::state::{sanitize_stored, StoredSelection};

#[test]
fn embedded_catalog_covers_ten_templates_ten_locales_and_71_apps() {
    let catalog = catalog().expect("embedded catalog must parse");
    assert_eq!(catalog.version, 1);
    assert_eq!(catalog.templates.len(), 10);
    let app_count: usize = catalog.app_groups.values().map(Vec::len).sum();
    assert_eq!(app_count, 71, "catalog must cover all 71 registry app IDs");
    for template_id in TEMPLATE_ORDER {
        let template = catalog
            .templates
            .get(*template_id)
            .unwrap_or_else(|| panic!("missing template {template_id}"));
        assert_eq!(template.locales.len(), 10, "{template_id} needs ten locales");
        assert_eq!(template.staff.len(), 5, "{template_id} needs five colleagues");
        for locale in SUPPORTED_LOCALES {
            let assets = template
                .locales
                .get(*locale)
                .unwrap_or_else(|| panic!("{template_id} missing locale {locale}"));
            for kind in ASSET_KINDS {
                assert!(assets.contains_key(*kind), "{template_id}/{locale} missing {kind}");
            }
        }
    }
}

#[test]
fn group_normalization_orders_and_rejects_unknown_groups() {
    let groups = normalize_groups(&[
        "utilities".to_string(),
        "collaboration".to_string(),
        "collaboration".to_string(),
    ])
    .expect("known groups normalize");
    assert_eq!(groups, vec!["collaboration".to_string(), "utilities".to_string()]);
    assert!(normalize_groups(&["not-a-group".to_string()]).is_err());
}

#[test]
fn default_groups_include_independent_groups_from_the_issue_table() {
    let education = default_groups("education");
    assert!(education.contains(&"collaboration".to_string()));
    assert!(education.contains(&"work".to_string()));
    assert!(education.contains(&"billing".to_string()));
    assert!(education.contains(&"utilities".to_string()));

    let media = default_groups("media-marketing");
    assert!(media.contains(&"creative".to_string()));
}

#[test]
fn sanitize_stored_drops_unknown_template_and_groups() {
    let state = sanitize_stored(StoredSelection {
        template: Some("nope".to_string()),
        groups: vec!["collaboration".to_string()],
        revision: 4,
        locale: Some("sv".to_string()),
        last_template: Some("education".to_string()),
    });
    assert!(state.template.is_none());
    assert!(state.groups.is_empty());
    assert_eq!(state.revision, 4);
    assert!(state.locale.is_none());
    assert_eq!(state.last_template.as_deref(), Some("education"));
}

#[test]
fn sample_catalog_paths_stay_on_the_fixed_origin() {
    use super::workday_model::{resolve_catalog_url, safe_archive_path, CATALOG_ORIGIN};
    let url = resolve_catalog_url("v1/education/pt-BR/brief.docx").expect("relative path");
    assert!(url.starts_with(CATALOG_ORIGIN));
    for bad in [
        "/absolute/path",
        "../secret",
        "v1/../secret",
        "https://evil.example/file",
        "v1//brief.docx",
        "v1/education/brief.docx?x=1",
        "v1\\education\\brief.docx",
    ] {
        assert!(resolve_catalog_url(bad).is_err(), "{bad} must be refused");
    }
    assert!(safe_archive_path("EDU-126 Revisão da turma.docx"));
    assert!(!safe_archive_path("../escape"));
    assert!(!safe_archive_path("/etc/passwd"));
    assert!(!safe_archive_path("a//b"));
}

#[test]
fn generated_colleague_passwords_are_strong_and_hash_with_argon2() {
    use super::workday_model::{generate_password, hash_password, verify_password};
    let first = generate_password();
    let second = generate_password();
    assert!(first.len() >= 24);
    assert_ne!(first, second);
    assert!(first.chars().any(|c| c.is_ascii_uppercase()));
    assert!(first.chars().any(|c| c.is_ascii_lowercase()));
    assert!(first.chars().any(|c| c.is_ascii_digit()));
    assert!(first.chars().any(|c| c == '!'));
    let hash = hash_password(&first).expect("hash");
    assert!(hash.starts_with("$argon2"), "hash must be canonical argon2");
    assert!(!hash.contains(&first), "hash must not contain plaintext");
    assert!(verify_password(&first, &hash));
    assert!(!verify_password(&second, &hash));
}

#[test]
fn workbook_cell_update_preserves_formulas_and_updates_cached_values() {
    use super::workday_model::set_xlsx_cell;
    let xml = r#"<x:worksheet><x:sheetData><x:row r="8"><x:c r="E8" s="21" t="n"><x:v>12</x:v></x:c><x:c r="F8" s="22" t="n"><x:f>IF(COUNT(D8:E8)=2,D8-E8,"")</x:f><x:v>4</x:v></x:c></x:row></x:sheetData></x:worksheet>"#;
    let updated = set_xlsx_cell(xml, "E8", "13").expect("E8 updated");
    assert!(updated.contains(r#"<x:c r="E8" s="21" t="n"><x:v>13</x:v></x:c>"#));
    let updated = set_xlsx_cell(&updated, "F8", "3").expect("F8 updated");
    assert!(updated.contains(r#"<x:f>IF(COUNT(D8:E8)=2,D8-E8,"")</x:f><x:v>3</x:v>"#));
    assert!(set_xlsx_cell(xml, "Z99", "1").is_none());
}

#[test]
fn education_folders_include_localized_class_and_material_folders() {
    use super::workday_model::folder_labels;
    let pt = folder_labels("education", "pt-BR");
    assert!(pt.iter().any(|(key, label)| key == "classes" && label == "Turmas"));
    assert!(pt
        .iter()
        .any(|(key, label)| key == "materials" && label == "Materiais de aula"));
    let retail = folder_labels("retail", "en");
    assert!(!retail.iter().any(|(key, _)| key == "classes"));
}

#[test]
fn colleague_role_filter_hides_private_learner_records() {
    use super::workday_store::{record_visible_to_actor, RecordRow};
    use chrono::Utc;
    use serde_json::json;
    use uuid::Uuid;
    let make = |app_id: &str, payload: serde_json::Value, owner: Option<Uuid>| RecordRow {
        id: Uuid::nil(),
        app_id: app_id.to_string(),
        group_id: "collaboration".to_string(),
        record_key: "k".to_string(),
        record_type: "t".to_string(),
        payload,
        owner_participant_id: owner,
        version: 1,
        updated_at: Utc::now(),
    };
    let participant = Uuid::new_v4();
    let other = Uuid::new_v4();
    let email = "review@run-1.sample.invalid";
    let draft = make("mail", json!({"folder": "Drafts", "draft": true, "cc": email}), None);
    assert!(!record_visible_to_actor(&draft, "review", Some(participant), Some(email)));
    let inbox = make("mail", json!({"folder": "INBOX", "to": "learner@run-1.sample.invalid", "cc": email}), None);
    assert!(!record_visible_to_actor(&inbox, "review", Some(participant), Some(email)));
    let sent = make("mail", json!({"folder": "Sent", "cc": email}), None);
    assert!(record_visible_to_actor(&sent, "review", Some(participant), Some(email)));
    let approval = make("approvals", json!({"required_role": "review"}), None);
    assert!(record_visible_to_actor(&approval, "review", Some(participant), Some(email)));
    let owned = make("tasks", json!({"title": "private"}), Some(participant));
    assert!(record_visible_to_actor(&owned, "review", Some(participant), Some(email)));
    assert!(record_visible_to_actor(&draft, "learner", None, None));
    let learner_task = make("tasks", json!({"assignee_role": "learner"}), Some(other));
    assert!(!record_visible_to_actor(&learner_task, "review", Some(participant), Some(email)));
}

#[test]
fn sample_drive_mirror_stays_outside_the_ordinary_user_tree() {
    use super::workday_ops::drive_location;
    use uuid::Uuid;
    let owner = Uuid::new_v4();
    let (_, key) = drive_location(Uuid::new_v4(), owner, "Turmas/Planilha.xlsx");
    assert!(key.starts_with(".sample/"));
    assert!(!key.starts_with(&format!("users/{owner}/")));
    assert!(key.ends_with("Turmas/Planilha.xlsx"));
}
