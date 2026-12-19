use super::*;

#[test]
fn assistant_locale_parity() {
    let root = common::repo_root();
    let mut checks = Checks::new();
    let bundled = ["en", "it", "pt-BR", "ru"];

    let mut catalogs: std::collections::BTreeMap<&str, std::collections::BTreeMap<String, String>> =
        std::collections::BTreeMap::new();
    for locale in bundled {
        let relative = format!("botui/ui/suite/assistant/i18n/{locale}.js");
        if !common::path_exists(&root, &relative) {
            checks.check(false, format!("missing bundled assistant catalog: {locale}"));
            continue;
        }
        let source = read_text(&root, &relative);
        let dictionary = text_helpers::parse_bundled_catalog(&source);
        if dictionary.is_empty() {
            checks.check(false, format!("empty bundled catalog: {locale}"));
        }
        catalogs.insert(locale, dictionary);
    }

    let Some(english) = catalogs.get("en") else {
        checks.check(false, "English assistant catalog is missing");
        checks.finish("assistant_locale_parity");
        return;
    };
    checks.check(
        english.len() >= 300,
        "English assistant catalog is incomplete",
    );
    for locale in bundled {
        if locale == "en" {
            continue;
        }
        let Some(dictionary) = catalogs.get(locale) else {
            continue;
        };
        let mut same = 0usize;
        for (key, value) in english {
            if dictionary.get(key.as_str()) == Some(value) {
                same += 1;
            }
        }
        checks.check(
            same < english.len(),
            format!("{locale} is an English alias, not a translation"),
        );
    }

    let english_ftl = text_helpers::parse_ftl(&read_text(
        &root,
        "botlib/locales/en/ui-assistant.ftl",
    ));
    checks.check(
        english_ftl.len() >= 200,
        format!(
            "English ui-assistant catalogue is incomplete ({})",
            english_ftl.len()
        ),
    );
    let english_ids = english_ftl.keys().cloned().collect::<Vec<_>>();
    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/ui-assistant.ftl");
        if !common::path_exists(&root, &relative) {
            checks.check(false, format!("missing assistant catalogue: {locale}"));
            continue;
        }
        let entries = text_helpers::parse_ftl(&read_text(&root, &relative));
        let missing = english_ids
            .iter()
            .filter(|id| !entries.contains_key(id.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        if missing.is_empty() {
            checks.check(true, format!("{locale} carries all English catalogue ids"));
        } else {
            checks.check(
                false,
                format!(
                    "{locale} missing {}",
                    missing
                        .iter()
                        .take(6)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
    }

    let settings_pages = "botui/ui/suite/assistant/modules/09e_settings_pages.js";
    checks.file_contains(
        &root,
        settings_pages,
        "/api/i18n/locales",
        "Language page does not read /api/i18n/locales",
    );
    checks.file_contains(
        &root,
        settings_pages,
        "\"gb-locale\"",
        "Language page does not persist gb-locale",
    );
    checks.file_rejects(
        &root,
        settings_pages,
        r#"\[\s*\[\s*"pt-BR""#,
        "Language page still hard-codes a two-item list",
    );
    checks.file_contains(
        &root,
        "botui/ui/suite/assistant/modules/06_drive.js",
        "toLocaleDateString(A.locale",
        "Drive view does not format dates with the selected locale",
    );

    checks.finish("assistant_locale_parity");
}

#[test]
fn attachment_owner_unrecorded() {
    let root = common::repo_root();
    let mut checks = Checks::new();
    let key = "chat-attachment-owner-unrecorded";

    let route = "botserver/src/main_module/routes/chat_history/attachment.rs";
    for needle in [
        "X-GB-Attachment-Status",
        "\"owner-unrecorded\"",
        "StatusCode::NOT_FOUND",
        "attachment_owner_matches",
    ] {
        checks.file_contains(&root, route, needle, "preview fail-closed");
    }

    let channel = "botserver/src/main_module/routes/channel_support.rs";
    for needle in [
        "attachment_owner_token",
        "attachment_owner_path",
        "inbox_upload_name",
    ] {
        checks.file_contains(&root, channel, needle, "channel owner write");
    }

    for surface in [
        "botui/ui/suite/chat/messages/40_artifact.js",
        "botui/ui/suite/chat/assistant-parity/05_attach_panel.js",
        "botui/ui/suite/assistant/modules/13_attachpanel.js",
        "botui/ui/suite/drive/modules/05_files_conversation.js",
    ] {
        for needle in ["X-GB-Attachment-Status", key] {
            checks.file_contains(&root, surface, needle, "chat explanation");
        }
    }

    for locale in LOCALES {
        let relative = format!("botlib/locales/{locale}/ui-chat.ftl");
        checks.file_contains(
            &root,
            &relative,
            &format!("{key} ="),
            format!("catalog {locale}"),
        );
    }

    checks.finish("attachment_owner_unrecorded");
}
