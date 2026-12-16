use super::*;
use regex::Regex;
use std::error::Error;

const LOCALES: &[&str] = &["en", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const WORDING_KEYS: &[&str] = &["install.from-medium", "install.downloading"];
const URL: &str = r"(?i)\bhttps?://";
const SECRET_KEY: &str =
    r"(?i)pass(?:word)?|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|credential|auth";
const SECRET_VALUE: &str = concat!(
    r"gh[pousr]_[A-Za-z0-9]{20,}|sk-[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|",
    r"xox[baprs]-[A-Za-z0-9-]{10,}|eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn check_manifest_fields(value: &Value, path: &str, url: &Regex, key: &Regex, secret: &Regex) {
    match value {
        Value::Table(entries) => {
            for (name, entry) in entries {
                assert!(!key.is_match(name), "{path} contains a secret-looking key");
                check_manifest_fields(entry, &format!("{path}.{name}"), url, key, secret);
            }
        }
        Value::Array(entries) => {
            for (index, entry) in entries.iter().enumerate() {
                check_manifest_fields(entry, &format!("{path}[{index}]"), url, key, secret);
            }
        }
        Value::String(value) => {
            assert!(!url.is_match(value), "{path} contains an external URL");
            assert!(
                !secret.is_match(value),
                "{path} contains a secret-looking value"
            );
        }
        _ => {}
    }
}

#[test]
fn tracked_manifest_matches_component_pins_and_contains_no_urls_or_secrets(
) -> Result<(), Box<dyn Error>> {
    let root = repo_root();
    let manifest_path = root.join("desktop/os/provision/offline-payload.toml");
    let checksum_path = root.join("botserver/3rdparty.toml");
    let checksum_source = parse_toml(&checksum_path, &fs::read_to_string(&checksum_path)?)?;
    let manifest = parse_toml(&manifest_path, &fs::read_to_string(&manifest_path)?)?;
    let plan = plan(&manifest, Some(&checksum_source))?;
    assert!(!plan.payload_dir.is_empty());

    let entries = manifest
        .get("payload")
        .and_then(Value::as_array)
        .ok_or("missing payload entries")?;
    for entry in entries {
        let entry = entry.as_table().ok_or("payload entry must be a table")?;
        let id = field(entry, "id")?;
        let section = field(entry, "section")?;
        let key = field(entry, "key")?;
        let source = checksum_source
            .get(section)
            .and_then(Value::as_table)
            .and_then(|section| section.get(key))
            .and_then(Value::as_table)
            .ok_or("missing checksum entry")?;
        assert_eq!(
            field(entry, "sha256")?,
            optional_field(source, "sha256")?,
            "{id} checksum"
        );
    }
    check_manifest_fields(
        &Value::Table(manifest),
        "offline-payload.toml",
        &Regex::new(URL)?,
        &Regex::new(SECRET_KEY)?,
        &Regex::new(SECRET_VALUE)?,
    );
    Ok(())
}

#[test]
fn wizard_offline_copy_is_localized_and_uses_no_urls_or_secrets() -> Result<(), Box<dyn Error>> {
    let wizard = repo_root().join("botui/ui/wizard");
    let install_path = wizard.join("modules/20_install.js");
    let install = fs::read_to_string(install_path)?;
    let url = Regex::new(URL)?;
    let secret = Regex::new(SECRET_VALUE)?;
    assert!(
        !url.is_match(&install),
        "20_install.js contains an external URL"
    );
    assert!(
        !secret.is_match(&install),
        "20_install.js contains a secret-looking value"
    );
    let mut english = Vec::new();
    for locale in LOCALES {
        let catalog = fs::read_to_string(wizard.join("i18n").join(format!("{locale}.js")))?;
        assert!(!url.is_match(&catalog), "{locale} contains an external URL");
        assert!(
            !secret.is_match(&catalog),
            "{locale} contains a secret-looking value"
        );
        for (index, key) in WORDING_KEYS.iter().enumerate() {
            let key_pattern = regex::escape(key);
            let translated = Regex::new(&format!(r#""{key_pattern}"\s*:\s*"([^"]*)""#))?
                .captures(&catalog)
                .and_then(|capture| capture.get(1))
                .ok_or_else(|| format!("{locale} missing {key}"))?;
            let translated = translated.as_str();
            assert!(
                translated.contains("{name}"),
                "{locale} {key} needs {{name}}"
            );
            if *locale == "en" {
                english.push(translated.to_owned());
                let use_pattern = Regex::new(&format!(r#"t\(\s*"{key_pattern}""#))?;
                assert!(
                    use_pattern.is_match(&install),
                    "20_install.js must translate {key}"
                );
            } else {
                assert_ne!(translated, english[index], "{locale} {key} matches English");
            }
        }
    }
    Ok(())
}
