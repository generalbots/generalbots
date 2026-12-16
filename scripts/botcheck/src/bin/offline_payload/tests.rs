use super::*;

#[path = "contract.rs"]
mod contract;

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn manifest_fixture() -> Result<Table, String> {
    parse_toml(
        Path::new("payload fixture"),
        &format!(
            r#"
version = 1
arch = "x86_64"
os = "linux"
payload_dir = "desktop/os/image files"

[[payload]]
id = "core-component"
key = "core"
section = "components"
filename = "core.tar.gz"
sha256 = "{DIGEST}"
group = "core"

[[payload]]
id = "model"
key = "example"
section = "models"
filename = "example.gguf"
sha256 = "{DIGEST}"
group = "local_model"

[[payload]]
id = "extra"
key = "extra"
section = "components"
filename = "extra.zip"
sha256 = ""
sha256_sidecar = "extra.sha256"
group = "optional"
"#
        ),
    )
}

fn checksum_fixture() -> Result<Table, String> {
    let uppercase_pin = DIGEST.to_ascii_uppercase();
    parse_toml(
        Path::new("checksum fixture"),
        &format!(
            r#"
[components]
core = {{ filename = "core.tar.gz", sha256 = "{uppercase_pin}" }}
[components.extra]
filename = "extra.zip"
[models.example]
filename = "example.gguf"
sha256 = "{DIGEST}"
"#
        ),
    )
}

fn entry_mut(manifest: &mut Table, index: usize) -> Result<&mut Table, String> {
    manifest
        .get_mut("payload")
        .and_then(Value::as_array_mut)
        .and_then(|entries| entries.get_mut(index))
        .and_then(Value::as_table_mut)
        .ok_or_else(|| format!("missing fixture payload {index}"))
}

#[test]
fn emits_delimited_records_and_keeps_local_model_opt_in() -> Result<(), Box<dyn std::error::Error>>
{
    let manifest = manifest_fixture()?;
    let checksums = checksum_fixture()?;
    let plan = plan(&manifest, Some(&checksums))?;
    let mut staged = Vec::new();
    let mut notices = Vec::new();
    plan.write(&mut staged, &mut notices, false)?;
    let output = String::from_utf8(staged)?;
    assert_eq!(
        output,
        format!("desktop/os/image files\ncore-component|core.tar.gz|{DIGEST}|1|core|\nextra|extra.zip||0|optional|extra.sha256\n")
    );
    assert!(String::from_utf8(notices)?.contains("SKIP model: local-model artifact"));

    let mut staged = Vec::new();
    plan.write(&mut staged, io::sink(), true)?;
    assert!(
        String::from_utf8(staged)?.contains(&format!("model|example.gguf|{DIGEST}|1|local_model|"))
    );
    Ok(())
}

#[test]
fn rejects_unsafe_paths_and_delimiters() -> Result<(), String> {
    let cases = [
        ("filename", "../core.tar.gz"),
        ("filename", "/core.tar.gz"),
        ("filename", "SHA256SUMS.offline"),
        ("filename", ""),
        ("sha256_sidecar", "dir\\checksum.sha256"),
        ("sha256_sidecar", "checksum|injected"),
        ("id", "core|injected"),
        ("id", "core\nextra"),
    ];
    for (field, value) in cases {
        let mut manifest = manifest_fixture()?;
        entry_mut(&mut manifest, 0)?.insert(field.into(), Value::String(value.into()));
        assert!(plan(&manifest, None).is_err(), "{field}={value:?}");
    }
    for value in [
        "/etc",
        "../escape",
        "image/../../escape",
        "C:\\path",
        "path\nextra",
    ] {
        let mut manifest = manifest_fixture()?;
        manifest.insert("payload_dir".into(), Value::String(value.into()));
        assert!(plan(&manifest, None).is_err(), "payload_dir={value:?}");
    }
    Ok(())
}

#[test]
fn rejects_malformed_manifests_and_checksum_mismatches() -> Result<(), String> {
    for (field, value) in [
        ("id", "model"),
        ("filename", "example.gguf"),
        ("section", "other"),
        ("group", "other"),
        ("key", ""),
        ("key", "unknown"),
        ("sha256", "short"),
        ("filename", "valid-but-unpinned.tar.gz"),
        ("sha256", ""),
    ] {
        let mut manifest = manifest_fixture()?;
        entry_mut(&mut manifest, 0)?.insert(field.into(), Value::String(value.into()));
        assert!(
            plan(&manifest, Some(&checksum_fixture()?)).is_err(),
            "{field}={value:?}"
        );
    }

    let mut manifest = manifest_fixture()?;
    entry_mut(&mut manifest, 0)?.insert("sha256".into(), Value::Integer(1));
    assert!(plan(&manifest, None).is_err());
    let mut manifest = manifest_fixture()?;
    entry_mut(&mut manifest, 0)?.insert("filename".into(), Value::String("example.gguf".into()));
    assert!(plan(&manifest, None).is_err());
    let mut manifest = manifest_fixture()?;
    manifest.insert("version".into(), Value::Integer(2));
    assert!(plan(&manifest, None).is_err());
    let mut manifest = manifest_fixture()?;
    manifest.insert("arch".into(), Value::String("aarch64".into()));
    assert!(plan(&manifest, None).is_err());
    let manifest = manifest_fixture()?;
    assert!(plan(&manifest, Some(&Table::new())).is_err());
    assert!(parse_toml(Path::new("invalid.toml"), "version = 1\nversion = 2").is_err());
    Ok(())
}
