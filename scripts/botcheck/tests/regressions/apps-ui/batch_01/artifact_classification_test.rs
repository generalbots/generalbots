use super::artifact_classification_cases::artifact_classification_remaining;
use super::*;

#[test]
fn artifact_classification_3718() {
    let root = common::repo_root();
    let mut checks = Checks::new();

    let policy = "botui/ui/suite/js/artifact-classification.js";
    checks.file_contains(
        &root,
        policy,
        "window.GBArtifactClassification = api",
        "the shared policy exports GBArtifactClassification",
    );
    checks.file_contains(&root, policy, "function normalize(", "normalize is defined");
    checks.file_contains(&root, policy, "function evaluateOptions(", "evaluate is defined");
    checks.file_contains(&root, policy, "function bannerHtml(", "bannerHtml is defined");
    checks.file_contains(
        &root,
        policy,
        "function decorateThumbnails(",
        "decorateThumbnails is defined",
    );

    let now = "2026-12-15T00:00:00Z";

    // 1. Unclassified content fails closed for every artifact class.
    let unclassified = ac::normalize(&ac::Input::default());
    checks.check(unclassified.missing, "an empty metadata object is unclassified");
    let all_grant = ac::Grant {
        view: true,
        edit: true,
        download: true,
        print: true,
        export: true,
        reshare: true,
    };
    for artifact in [
        "thumbnail",
        "preview",
        "pdf",
        "presentation_preview",
        "search_excerpt",
        "attachment",
        "version",
        "export",
        "temporary_export",
        "reshare",
    ] {
        let decision = ac::evaluate(artifact, Some(&unclassified), all_grant, now);
        checks.check(
            decision.outcome == "deny" && decision.code == Some("classification_missing"),
            format!("unclassified {artifact} is refused"),
        );
    }

    // 2. An unknown level is not downgraded to internal/public.
    let unknown = ac::normalize(&ac::Input {
        level: Some("TS-SCI".to_string()),
        ..ac::Input::default()
    });
    checks.check(
        unknown.code() == Some("classification_unknown"),
        "an unknown level is classified as unknown",
    );
    let unknown_decision = ac::evaluate(
        "preview",
        Some(&unknown),
        ac::Grant {
            view: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        unknown_decision.code == Some("classification_unknown"),
        "an unknown level refuses the preview",
    );

    // 3. Internal preview is allowed for a viewer and carries the label.
    let internal = ac::normalize(&classification_input("internal"));
    let viewer = ac::Grant {
        view: true,
        ..ac::Grant::default()
    };
    let internal_preview = ac::evaluate("preview", Some(&internal), viewer, now);
    checks.check(
        internal_preview.outcome == "allow",
        "an internal viewer may open a preview",
    );
    checks.check(
        internal_preview
            .metadata
            .as_ref()
            .map(|metadata| metadata.classification.as_str())
            == Some("internal"),
        "the preview metadata keeps the internal level",
    );
    checks.check(
        internal_preview
            .metadata
            .as_ref()
            .map(|metadata| metadata.label.as_str())
            == Some("Fixture internal"),
        "the preview metadata keeps the authored label",
    );

    // 4. Restricted needs an authored label; a generic level name is not enough.
    let mut restricted_no_label_input = classification_input("restricted");
    restricted_no_label_input.label = Some(String::new());
    let restricted_no_label = ac::normalize(&restricted_no_label_input);
    let restricted_denied = ac::evaluate("preview", Some(&restricted_no_label), viewer, now);
    checks.check(
        restricted_denied.code == Some("classification_label_missing"),
        "a restricted preview without an authored label is refused",
    );
    checks.check(
        restricted_denied
            .alternative
            .as_deref()
            .map(|alternative| !alternative.is_empty())
            .unwrap_or(false),
        "the refusal carries an approved alternative",
    );
    let mut restricted_input = classification_input("restricted");
    restricted_input.label = Some("Project X".to_string());
    let restricted = ac::normalize(&restricted_input);
    let restricted_preview = ac::evaluate("preview", Some(&restricted), viewer, now);
    checks.check(
        restricted_preview.outcome == "allow",
        "a labelled restricted preview is allowed",
    );
    checks.check(
        restricted_preview
            .metadata
            .as_ref()
            .map(|metadata| metadata.label.as_str())
            == Some("Project X"),
        "the authored label survives",
    );

    // 5. Viewer / editor / export-authorized permission matrix.
    let mut export_input = classification_input("confidential");
    export_input.label = Some("Customer data".to_string());
    export_input.export_authorized = true;
    let export_classification = ac::normalize(&export_input);
    let preview_for_viewer =
        ac::evaluate("preview", Some(&export_classification), viewer, now);
    checks.check(
        preview_for_viewer.outcome == "allow",
        "viewer may preview a labelled document",
    );
    let editor_preview = ac::evaluate(
        "preview",
        Some(&export_classification),
        ac::Grant {
            view: true,
            edit: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        editor_preview.outcome == "allow",
        "editor may preview a labelled document",
    );
    let editor_export = ac::evaluate(
        "export",
        Some(&export_classification),
        ac::Grant {
            view: true,
            edit: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        editor_export.code == Some("artifact_export_denied"),
        "editing does not imply export permission",
    );
    let export_authorized = ac::evaluate(
        "export",
        Some(&export_classification),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        export_authorized.outcome == "allow",
        "an export-authorized user may export when the source policy allows it",
    );
    checks.check(
        export_authorized
            .metadata
            .as_ref()
            .map(|metadata| metadata.durable)
            == Some(true),
        "an export is a durable artifact",
    );
    checks.check(
        export_authorized
            .metadata
            .as_ref()
            .map(|metadata| metadata.classification.as_str())
            == Some("confidential"),
        "the export metadata carries the level",
    );

    // 5b. The source policy is independent from the caller's permission.
    let mut no_source_input = classification_input("confidential");
    no_source_input.label = Some("Customer data".to_string());
    let no_source_export = ac::evaluate(
        "export",
        Some(&ac::normalize(&no_source_input)),
        ac::Grant {
            view: true,
            export: true,
            download: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        no_source_export.code == Some("artifact_export_policy_denied"),
        "an export-authorized caller is still refused by the source policy",
    );

    // 5c. Print is its own permission.
    let print_denied = ac::evaluate(
        "pdf",
        Some(&export_classification),
        ac::Grant {
            view: true,
            export: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        print_denied.code == Some("artifact_print_denied"),
        "export does not imply print",
    );
    let print_allowed = ac::evaluate(
        "pdf",
        Some(&export_classification),
        ac::Grant {
            view: true,
            print: true,
            ..ac::Grant::default()
        },
        now,
    );
    checks.check(
        print_allowed.outcome == "allow",
        "print-authorized user may print a hosted PDF",
    );

    artifact_classification_remaining(&mut checks, viewer, now);

    checks.finish("artifact_classification_3718");
}
