use super::*;

pub(crate) fn artifact_classification_remaining(checks: &mut Checks, viewer: ac::Grant, now: &str) {
    // 6. A classification change while a conversion is pending is re-read.
    let before = ac::normalize(&classification_input("internal"));
    let pending = ac::evaluate(
        "export",
        Some(&before),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        pending.code == Some("artifact_export_policy_denied"),
        "the pending conversion is evaluated against the current classification",
    );
    let mut after_input = classification_input("restricted");
    after_input.label = Some("Project X".to_string());
    after_input.export_authorized = true;
    let after = ac::normalize(&after_input);
    let converted = ac::evaluate(
        "export",
        Some(&after),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        converted.outcome == "allow",
        "the changed classification is applied before completion",
    );
    checks.check(
        converted
            .metadata
            .as_ref()
            .map(|metadata| metadata.label.as_str())
            == Some("Project X"),
        "the changed label is carried into the artifact metadata",
    );

    // 7. Expiry of a hosted preview.
    let mut expiring_input = classification_input("internal");
    expiring_input.expires_at = Some("2026-12-15T00:00:00Z".to_string());
    let expiring = ac::normalize(&expiring_input);
    let expired = ac::evaluate("preview", Some(&expiring), viewer, now);
    checks.check(
        expired.code == Some("artifact_preview_expired"),
        "a hosted preview at/after its deadline is refused",
    );
    let not_yet = ac::evaluate(
        "preview",
        Some(&expiring),
        viewer,
        "2026-12-14T23:59:00Z",
    );
    checks.check(
        not_yet.outcome == "allow",
        "a hosted preview before its deadline is served",
    );

    // 7b. A temporary export needs an expiry.
    let mut temporary_input = classification_input("internal");
    temporary_input.export_authorized = true;
    let temporary = ac::normalize(&temporary_input);
    let no_expiry = ac::evaluate(
        "temporary_export",
        Some(&temporary),
        ac::Grant {
            view: true,
            export: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        no_expiry.code == Some("artifact_expiry_missing"),
        "a temporary export without an expiry is refused",
    );
    let mut with_expiry_input = classification_input("internal");
    with_expiry_input.export_authorized = true;
    with_expiry_input.expires_at = Some("2026-12-15T01:00:00Z".to_string());
    let with_expiry = ac::normalize(&with_expiry_input);
    let temporary_allowed = ac::evaluate(
        "temporary_export",
        Some(&with_expiry),
        ac::Grant {
            view: true,
            export: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        temporary_allowed.outcome == "allow"
            && temporary_allowed
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.expires_at.as_deref())
                .is_some(),
        "a temporary export within its expiry is allowed with cleanup metadata",
    );

    // 8. Explicitly shareable documents keep the approved audience.
    let mut shareable_input = classification_input("confidential");
    shareable_input.label = Some("Partner brief".to_string());
    shareable_input.shareable = true;
    shareable_input.audience = vec!["partner@example.test".to_string()];
    let shareable = ac::normalize(&shareable_input);
    let reshare = ac::evaluate(
        "reshare",
        Some(&shareable),
        ac::Grant {
            view: true,
            reshare: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        reshare.outcome == "allow",
        "an explicitly shareable document may be reshared",
    );
    checks.check(
        reshare
            .metadata
            .as_ref()
            .map(|metadata| {
                metadata.audience.len() == 1
                    && metadata.audience[0].as_str() == "partner@example.test"
            })
            == Some(true),
        "the approved audience is carried into the artifact metadata",
    );
    let mut no_audience_input = classification_input("confidential");
    no_audience_input.label = Some("Partner brief".to_string());
    no_audience_input.shareable = true;
    let no_audience = ac::normalize(&no_audience_input);
    let no_audience_decision = ac::evaluate(
        "reshare",
        Some(&no_audience),
        ac::Grant {
            view: true,
            reshare: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        no_audience_decision.code == Some("artifact_reshare_denied"),
        "shareable without a named audience does not become public",
    );

    // 9. Thumbnail downgrade and banner escaping.
    let mut watermarked_input = classification_input("restricted");
    watermarked_input.label = Some("Project <X>".to_string());
    watermarked_input.watermark = Some("PROJECT & X".to_string());
    watermarked_input.export_authorized = true;
    let watermarked = ac::normalize(&watermarked_input);
    let thumbnail = ac::evaluate("thumbnail", Some(&watermarked), viewer, now);
    checks.check(
        thumbnail.outcome == "downgrade",
        "a thumbnail without the watermark is a downgrade",
    );
    checks.check(
        thumbnail
            .metadata
            .as_ref()
            .map(|metadata| metadata.downgraded)
            == Some(true),
        "the downgrade is explicit in metadata",
    );
    let Some(thumbnail_metadata) = thumbnail.metadata.as_ref() else {
        assert!(false, "thumbnail downgrade carries metadata");
        return;
    };
    let banner = ac::banner_html(thumbnail_metadata);
    checks.check(
        banner.contains("Project &lt;X&gt;"),
        "the banner escapes the authored label",
    );
    checks.check(
        banner.contains("PROJECT &amp; X"),
        "the banner escapes the watermark",
    );
    checks.check(
        banner.contains("gb-artifact-classification-downgrade"),
        "the banner shows the downgrade",
    );

    // 10. Job metadata and banner never contain content/token/path slots.
    let metadata_json = serde_json::json!({
        "artifact": thumbnail_metadata.artifact.clone(),
        "classification": thumbnail_metadata.classification.clone(),
        "label": thumbnail_metadata.label.clone(),
        "watermark": thumbnail_metadata.watermark.clone(),
        "sourceRevision": thumbnail_metadata.source_revision.clone(),
        "audience": thumbnail_metadata.audience.clone(),
        "expiresAt": thumbnail_metadata.expires_at.clone(),
        "storageOwner": thumbnail_metadata.storage_owner.clone(),
        "cleanupRule": thumbnail_metadata.cleanup_rule.clone(),
        "durable": thumbnail_metadata.durable,
        "downgraded": thumbnail_metadata.downgraded,
    })
    .to_string();
    for key in ["content", "token", "path", "body", "recipient"] {
        checks.check(
            !metadata_json.contains(key),
            format!("artifact metadata has no {key} field"),
        );
    }

    // 11. A response without metadata fails closed; an invalid header falls back.
    checks.check(
        ac::read_response(None).is_none(),
        "a response without artifact metadata returns null, not a public default",
    );
    let invalid = ac::read_response(Some("{not json"));
    checks.check(
        invalid
            .as_ref()
            .map(|classification| classification.code() == Some("classification_invalid"))
            == Some(true),
        "an unreadable artifact metadata header is refused",
    );

    // 12. Thumbnail decoration refuses unclassified nodes.
    let mut nodes = vec![
        ac::ThumbNode {
            classification: Some(String::new()),
            label: None,
            watermark: None,
            already_classified: false,
            inserted_html: None,
            marked: false,
        },
        ac::ThumbNode {
            classification: Some("restricted".to_string()),
            label: Some("Project X".to_string()),
            watermark: None,
            already_classified: false,
            inserted_html: None,
            marked: false,
        },
    ];
    let count = ac::decorate_thumbnails(&mut nodes);
    checks.check(count == 1, "only the classified thumbnail is decorated");
    let mut decorated = Vec::new();
    for node in &nodes {
        if node.marked {
            decorated.push("set".to_string());
        }
        if let Some(html) = &node.inserted_html {
            decorated.push(html.clone());
        }
    }
    checks.check(
        decorated.iter().any(|value| value.contains("Project X")),
        "the classified thumbnail shows its label",
    );

}
