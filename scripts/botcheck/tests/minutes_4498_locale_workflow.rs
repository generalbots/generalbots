//! Offline source contract for Minutes issue #4498.
//!
//! The Minutes toolbar, tabs and in-page dialogs must stay in one language
//! through a whole workflow, including a delayed catalog and a runtime locale
//! switch with unsaved form text. This guards the static markup, the save
//! feedback strings and all ten locale catalogs.

use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

const NEW_KEYS: [&str; 21] = [
    "minutes-tab-upcoming",
    "minutes-tab-transcripts",
    "minutes-tab-actions",
    "minutes-label-title",
    "minutes-label-time",
    "minutes-label-duration",
    "minutes-action-schedule-submit",
    "minutes-label-meeting-id",
    "minutes-label-meeting-id-optional",
    "minutes-label-notes",
    "minutes-action-create",
    "minutes-attendance-title",
    "minutes-label-status",
    "minutes-label-type",
    "minutes-label-content",
    "minutes-option-minutes",
    "minutes-option-transcript",
    "minutes-save-success",
    "minutes-save-error",
    "minutes-error-fallback",
    "minutes-error-id-required",
];

const JS_KEYS: [&str; 4] = [
    "minutes-save-success",
    "minutes-save-error",
    "minutes-error-fallback",
    "minutes-error-id-required",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("Minutes source file")
}

fn catalog(locale: &str) -> String {
    let dir = root().join("botlib/locales").join(locale);
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("locale directory")
        .filter_map(|entry| entry.ok().map(|item| item.path()))
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("ftl"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|path| fs::read_to_string(path).expect("locale catalog"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn value_of(source: &str, key: &str) -> String {
    for line in source.lines() {
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(value) = rest.strip_prefix('=') else {
            continue;
        };
        return value.trim().to_string();
    }
    String::new()
}

fn count_of(source: &str, key: &str) -> usize {
    source
        .lines()
        .filter(|line| {
            line.strip_prefix(key)
                .map(|rest| rest.trim_start().starts_with('='))
                .unwrap_or(false)
        })
        .count()
}

fn attr_values(source: &str, attr: &str) -> Vec<String> {
    let needle = format!("{attr}=\"");
    let mut values = Vec::new();
    let mut rest = source;
    while let Some(index) = rest.find(&needle) {
        let after = &rest[index + needle.len()..];
        let Some(end) = after.find('"') else {
            break;
        };
        values.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    values
}

fn tags<'a>(source: &'a str, name: &str) -> Vec<&'a str> {
    let needle = format!("<{name}");
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(index) = rest.find(&needle) {
        let tag = &rest[index..];
        let Some(end) = tag.find('>') else {
            break;
        };
        found.push(&tag[..=end]);
        rest = &tag[end + 1..];
    }
    found
}

#[test]
fn minutes_toolbar_tabs_and_dialogs_use_catalog_keys() {
    let html = read("botui/ui/suite/minutes/minutes.html");
    for marker in [
        "id=\"min-meeting-modal\"",
        "id=\"min-action-modal\"",
        "id=\"min-attendance-modal\"",
        "id=\"min-doc-modal\"",
        "id=\"min-sign-modal\"",
        "onsubmit=\"return submitMinuteForm(event, '/api/minutes/forms/meeting')\"",
        "onsubmit=\"return submitMinuteForm(event, '/api/minutes/forms/action')\"",
        "onsubmit=\"return submitMinuteForm(event, '/api/minutes/forms/document')\"",
        "onsubmit=\"return submitMinuteFormWithId(event, 'min-attendance-meeting', '/api/minutes/forms/attendance/')\"",
        "onsubmit=\"return submitMinuteFormWithId(event, 'min-sign-doc', '/api/minutes/forms/sign/')\"",
    ] {
        assert!(html.contains(marker), "Minutes dialog contract missing: {marker}");
    }

    for key in [
        "minutes-tab-upcoming",
        "minutes-tab-live",
        "minutes-tab-transcripts",
        "minutes-tab-documents",
        "minutes-tab-actions",
        "workspace-templates",
        "minutes-tab-signatures",
        "minutes-action-schedule",
        "minutes-action-new",
        "minutes-action-attendance",
        "minutes-action-create-document",
        "minutes-action-signature",
        "action-refresh",
        "minutes-action-schedule-submit",
        "minutes-action-create",
        "minutes-attendance-title",
        "minutes-editor-title",
        "minutes-digital-signature-title",
        "minutes-action-register",
        "minutes-action-sign",
        "action-cancel",
        "action-save",
    ] {
        assert!(
            attr_values(&html, "data-i18n").iter().any(|value| value == key),
            "minutes.html must translate {key}"
        );
    }

    for placeholder in [
        "minutes-placeholder-location",
        "minutes-placeholder-meeting-id",
        "minutes-placeholder-participant",
        "minutes-placeholder-document-id",
    ] {
        assert!(
            attr_values(&html, "data-i18n-placeholder")
                .iter()
                .any(|value| value == placeholder),
            "minutes.html must translate placeholder {placeholder}"
        );
    }

    for label in [
        "minutes-label-title",
        "minutes-label-time",
        "minutes-label-duration",
        "minutes-label-meeting-id",
        "minutes-label-meeting-id-optional",
        "minutes-label-notes",
        "minutes-label-status",
        "minutes-label-type",
        "minutes-label-content",
    ] {
        assert!(
            attr_values(&html, "data-i18n").iter().any(|value| value == label),
            "minutes.html must translate label {label}"
        );
    }

    let hardcoded_portuguese = [
        "Próximas",
        "Transcrições",
        "Ações",
        "Agendar reunião",
        "Título",
        "Hora",
        "Duração (min)",
        "Agendar",
        "Nova ação",
        "Responsável",
        "Prazo",
        "Prioridade",
        "Baixa",
        "Média",
        "Alta",
        "Crítica",
        "Notas",
        "Criar",
        "Confirmação de presença",
        "ID da reunião",
        "Participante",
        "Confirmado",
        "Recusado",
        "Talvez",
        "Registrar",
        "Editor de ata",
        "Tipo",
        "Ata",
        "Transcrição",
        "Conteúdo",
        "Assinatura digital",
        "ID do documento",
        "Assinante",
        "Assinar",
    ];
    for literal in hardcoded_portuguese {
        assert!(
            !html.contains(literal),
            "minutes.html still ships hardcoded PT text: {literal}"
        );
    }

    for english in [
        ">Upcoming</button>",
        ">Transcripts</button>",
        ">Actions</button>",
        "<h3 data-i18n=\"minutes-action-schedule\">Schedule meeting</h3>",
        "<h3 data-i18n=\"minutes-action-new\">New action</h3>",
        "<h3 data-i18n=\"minutes-attendance-title\">Attendance confirmation</h3>",
        "<h3 data-i18n=\"minutes-editor-title\">Minutes editor</h3>",
        "<h3 data-i18n=\"minutes-digital-signature-title\">Digital signature</h3>",
        "data-i18n=\"minutes-action-schedule-submit\">Schedule</button>",
        "data-i18n=\"minutes-action-create\">Create</button>",
        "data-i18n=\"minutes-action-register\">Register</button>",
        "data-i18n=\"minutes-action-sign\">Sign</button>",
    ] {
        assert!(
            html.contains(english),
            "delayed-catalog fallback must stay English: {english}"
        );
    }
}

#[test]
fn fields_names_dates_and_translation_targets_stay_intact() {
    let html = read("botui/ui/suite/minutes/minutes.html");

    for field in [
        "<input name=\"title\" required>",
        "<input type=\"date\" name=\"date\" required>",
        "<input type=\"time\" name=\"time\" required>",
        "<input type=\"number\" name=\"duration\" value=\"30\" min=\"5\" required>",
        "<input name=\"location\" data-i18n-placeholder=\"minutes-placeholder-location\">",
        "<input name=\"meeting_id\" data-i18n-placeholder=\"minutes-placeholder-meeting-id\">",
        "<input name=\"owner\" required>",
        "<input type=\"date\" name=\"due\">",
        "<select name=\"priority\">",
        "<textarea name=\"notes\" rows=\"2\"></textarea>",
        "<input id=\"min-attendance-meeting\" name=\"meeting_id\" required data-i18n-placeholder=\"minutes-placeholder-meeting-id\">",
        "<input name=\"attendee\" required data-i18n-placeholder=\"minutes-placeholder-participant\">",
        "<select name=\"status\">",
        "<input name=\"title\" required>",
        "<select name=\"kind\">",
        "<textarea name=\"content\" rows=\"4\"></textarea>",
        "<input id=\"min-sign-doc\" name=\"document_id\" required data-i18n-placeholder=\"minutes-placeholder-document-id\">",
        "<input name=\"signer\" required data-i18n-placeholder=\"minutes-placeholder-participant\">",
    ] {
        assert!(html.contains(field), "Minutes form control changed: {field}");
    }

    for option in [
        "<option value=\"low\" data-i18n=\"minutes-priority-low\">Low</option>",
        "<option value=\"medium\" selected data-i18n=\"minutes-priority-medium\">Medium</option>",
        "<option value=\"high\" data-i18n=\"minutes-priority-high\">High</option>",
        "<option value=\"critical\" data-i18n=\"minutes-priority-critical\">Critical</option>",
        "<option value=\"confirmed\" selected data-i18n=\"minutes-status-confirmed\">Confirmed</option>",
        "<option value=\"declined\" data-i18n=\"minutes-status-declined\">Declined</option>",
        "<option value=\"tentative\" data-i18n=\"minutes-status-tentative\">Maybe</option>",
        "<option value=\"minutes\" selected data-i18n=\"minutes-option-minutes\">Minutes</option>",
        "<option value=\"transcript\" data-i18n=\"minutes-option-transcript\">Transcript</option>",
        "<option value=\"summary\" data-i18n=\"minutes-option-summary\">Summary</option>",
    ] {
        assert!(html.contains(option), "option value or route changed: {option}");
    }

    // Locale switching must only rewrite label text nodes. No form control
    // carries data-i18n (which could overwrite its value/attributes), and each
    // label keeps its translated text in a span beside the control.
    for name in ["input", "select", "textarea"] {
        for tag in tags(&html, name) {
            assert!(
                !tag.contains("data-i18n=\""),
                "form control must not carry data-i18n: {tag}"
            );
        }
    }
    let label_count = html.matches("<label>").count();
    let translated_label_count = html.matches("<label><span data-i18n=\"").count();
    assert_eq!(label_count, 20, "Minutes keeps all twenty field labels");
    assert_eq!(
        label_count, translated_label_count,
        "every Minutes label must translate a span and keep its input intact"
    );
    assert!(
        !html.contains("<label data-i18n="),
        "labels must not translate over embedded controls"
    );

    let elements = read("botui/ui/suite/js/i18n-elements.js");
    for contract in [
        "EMBEDDED_CONTROLS",
        "node.nodeType !== 3",
        "node.nodeValue = value",
        "if (hasEmbeddedControl(element)) return false;",
    ] {
        assert!(
            elements.contains(contract),
            "element translator must preserve embedded controls: {contract}"
        );
    }
}

#[test]
fn minutes_feedback_and_catalogs_cover_every_supported_locale() {
    let html = read("botui/ui/suite/minutes/minutes.html");
    let js = read("botui/ui/suite/minutes/minutes.js");

    for contract in [
        "minText(\"minutes-save-success\", \"Saved successfully.\")",
        "minText(\"minutes-save-error\", \"Error: {message}\", { message: detail })",
        "minText(\"minutes-error-fallback\", \"failed\")",
        "minText(\"minutes-error-id-required\", \"Enter the ID.\")",
        "note.setAttribute(\"role\", \"status\")",
        "note.setAttribute(\"aria-live\", \"polite\")",
    ] {
        assert!(js.contains(contract), "Minutes save feedback missing: {contract}");
    }
    for legacy in ["Salvo com sucesso", "Informe o ID", "Erro: ", "\"falha\""] {
        assert!(
            !js.contains(legacy),
            "minutes.js still ships hardcoded PT feedback: {legacy}"
        );
    }

    let mut html_keys = attr_values(&html, "data-i18n");
    html_keys.extend(attr_values(&html, "data-i18n-placeholder"));
    html_keys.extend(JS_KEYS.iter().map(|key| key.to_string()));

    for locale in LOCALES {
        let source = catalog(locale);
        for key in NEW_KEYS {
            assert_eq!(
                count_of(&source, key),
                1,
                "{locale} must define {key} exactly once"
            );
            let value = value_of(&source, key);
            assert!(!value.is_empty(), "{locale} must translate {key}");
            assert_ne!(value, key, "{locale} must not echo {key}");
        }
        for key in &html_keys {
            assert_eq!(
                count_of(&source, key),
                1,
                "{locale} must define {key} exactly once"
            );
            assert!(
                !value_of(&source, key).is_empty(),
                "{locale} must translate {key}"
            );
        }
        assert!(
            value_of(&source, "minutes-save-error").contains("{message}"),
            "{locale} must keep the {{message}} placeholder"
        );
    }

    let en = catalog("en");
    let pt = catalog("pt-BR");
    for (key, expected) in [
        ("minutes-action-schedule", "Schedule meeting"),
        ("minutes-action-schedule-submit", "Schedule"),
        ("minutes-tab-upcoming", "Upcoming"),
        ("minutes-tab-transcripts", "Transcripts"),
        ("minutes-tab-actions", "Actions"),
        ("minutes-attendance-title", "Attendance confirmation"),
        ("minutes-save-success", "Saved successfully."),
        ("minutes-save-error", "Error: {message}"),
        ("minutes-error-id-required", "Enter the ID."),
    ] {
        assert_eq!(value_of(&en, key), expected, "en keeps {key}");
    }
    for (key, expected) in [
        ("minutes-action-schedule", "Agendar reunião"),
        ("minutes-action-schedule-submit", "Agendar"),
        ("minutes-tab-upcoming", "Próximas"),
        ("minutes-tab-transcripts", "Transcrições"),
        ("minutes-tab-actions", "Ações"),
        ("minutes-attendance-title", "Confirmação de presença"),
        ("minutes-save-success", "Salvo com sucesso."),
        ("minutes-save-error", "Erro: {message}"),
        ("minutes-error-fallback", "falha"),
        ("minutes-error-id-required", "Informe o ID."),
    ] {
        assert_eq!(value_of(&pt, key), expected, "pt-BR keeps {key}");
    }
}
