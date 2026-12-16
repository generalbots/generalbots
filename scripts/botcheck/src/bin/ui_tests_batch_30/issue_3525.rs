use super::common::{assert_locale_keys, read_repo};

#[path = "plugin_model.rs"]
mod plugin_model;

use self::plugin_model::Workflow;

const SUCCESS_HTML: &str = "<div id=\"plugin-list\" data-plugin-upload=\"installed\" data-signing=\"configured\"><div class=\"plugin-card active\" data-plugin-name=\"sample\" data-plugin-version=\"2.0.0\" data-plugin-status=\"enabled\" data-plugin-installed=\"signed\" data-plugin-runtime=\"registered\" data-plugin-permissions=\"plugin:call\" data-plugin-functions=\"ping, pong\"></div></div>";
const DENIED_HTML: &str = "<div id=\"plugin-list\" data-plugin-upload=\"denied\" data-signing=\"configured\"><div class=\"alert alert-error\" role=\"alert\">Invalid manifest</div></div>";
const MISSING_HTML: &str = "<div id=\"plugin-list\" data-plugin-upload=\"denied\" data-signing=\"missing\"><div class=\"alert alert-error\" role=\"alert\">Plugin signing is not configured</div></div>";
const MANIFEST_JSON: &str = r#"{"name":"sample","version":"2.0.0","description":"Sample plugin","permissions":["plugin:call"],"functions":[{"name":"ping"},{"name":"pong"}]}"#;

#[test]
fn issue_3525_plugin_workflow_contract() -> Result<(), String> {
    let workflow_src = read_repo("botui/ui/suite/plugins/plugins-workflow.js")?;
    for needle in [
        "function signingMissing()",
        "function uploadOutcome(root, name, version)",
        "if (root.getAttribute('data-signing') === 'missing') return 'denied';",
        "root.querySelector('.alert-error')",
        "marker === 'installed'",
        "data-plugin-details",
        "data-plugin-installed",
        "data-plugin-runtime",
        "Plugin installed",
        "No manifest can be installed",
        "did not accept",
    ] {
        assert!(
            workflow_src.contains(needle),
            "plugins-workflow.js contains {needle:?}"
        );
    }

    let booted = Workflow::boot("missing", None);
    assert!(booted.upload_disabled, "upload is disabled without a key");
    assert_eq!(booted.upload_aria_disabled, "true");
    assert!(
        booted
            .upload_title
            .as_deref()
            .unwrap_or("")
            .to_lowercase()
            .contains("signing"),
        "the reason is exposed"
    );
    let mut booted = booted;
    booted.change_input(MANIFEST_JSON);
    assert_eq!(booted.readers, 0, "no file is read before signing is configured");
    assert!(
        booted.status.to_lowercase().contains("signing"),
        "the refusal names signing"
    );
    assert!(
        !booted.status.to_lowercase().contains("installed"),
        "nothing is reported as installed"
    );
    assert_eq!(booted.calls, 0, "no upload request is sent");

    let mut preview = Workflow::boot("configured", None);
    preview.change_input(MANIFEST_JSON);
    assert!(!preview.preview_hidden, "the preview opens");
    assert!(preview.preview_body.contains("Manifest version"));
    assert!(preview.preview_body.contains("Not installed"));
    assert!(preview.preview_body.contains("plugin:call"));
    assert!(preview.preview_body.contains("ping") && preview.preview_body.contains("pong"));

    let mut denied = Workflow::boot("configured", None);
    denied.change_input(MANIFEST_JSON);
    denied.install_pending(DENIED_HTML);
    assert!(!denied.status.contains("Plugin installed"), "no false success");
    assert!(denied.status.contains("did not accept"), "the refusal is stated");
    assert_eq!(denied.list.get("data-signing"), Some("configured"));

    let mut missing = Workflow::boot("configured", None);
    missing.change_input(MANIFEST_JSON);
    missing.install_pending(MISSING_HTML);
    assert!(!missing.status.contains("Plugin installed"), "no false success");
    assert!(
        missing.status.to_lowercase().contains("signing key"),
        "the missing key is named"
    );
    assert_eq!(missing.list.get("data-signing"), Some("missing"));
    assert!(missing.preview_hidden, "the preview closes on the signing refusal");

    let mut success = Workflow::boot("configured", None);
    success.change_input(MANIFEST_JSON);
    success.install_pending(SUCCESS_HTML);
    assert!(success.status.contains("Plugin installed"));
    assert!(success.preview_hidden);
    assert_eq!(success.list.get("data-plugin-upload"), Some("installed"));
    success.open_first_details();
    assert!(!success.detail_hidden);
    assert!(success.detail_body.to_lowercase().contains("signature verified"));
    assert!(success.detail_body.contains("Activation status"));
    assert!(success.detail_body.contains("Enabled"));
    assert!(success.detail_body.contains("Registered in this server process"));
    assert!(success.detail_body.contains("plugin:call"));
    assert!(
        success.detail_body.contains("ping, pong")
            || (success.detail_body.contains("ping") && success.detail_body.contains("pong"))
    );
    Ok(())
}

#[test]
fn issue_3525_plugin_sources_and_locales() -> Result<(), String> {
    let render = read_repo("botserver/crates/botdesigner/src/plugin_manifest/render.rs")?;
    let handlers = read_repo("botserver/crates/botdesigner/src/plugin_manifest/handlers.rs")?;
    assert!(render.contains("data-plugin-installed=\"signed\""), "signed installs are marked");
    assert!(render.contains("data-plugin-runtime=\"{runtime}\""), "runtime registration is marked");
    assert!(render.contains("data-plugin-functions=\"{funcs_attr}\""), "functions are exposed");
    assert!(render.contains("data-plugin-upload=\"{marker}\""), "upload outcomes are marked");
    assert!(handlers.contains("Some(\"installed\")"), "only an accepted upload is marked installed");
    assert!(handlers.contains("data-plugin-upload=\"denied\""), "error panels are marked denied");

    assert_locale_keys(
        "botlib/locales/{locale}/ui-app-workflows.ftl",
        &[
            "plugins-detail-install",
            "plugins-detail-installed",
            "plugins-detail-not-installed",
            "plugins-detail-registered",
            "plugins-detail-not-registered",
            "plugins-preview-version",
            "plugins-preview-current",
            "plugins-preview-not-installed",
            "plugins-upload-denied",
            "plugins-signing-blocked",
        ],
    )?;
    let page = read_repo("botui/ui/suite/plugins/plugins.html")?;
    assert!(page.contains("/suite/plugins/plugins-workflow.js"));
    assert!(page.contains("id=\"plugin-preview\"") && page.contains("id=\"plugin-detail\""));
    Ok(())
}
