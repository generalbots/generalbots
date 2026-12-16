//! Validates the offline ISO manifest and emits a plan for the staging script.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use toml::{Table, Value};

struct Payload<'a> {
    id: &'a str,
    filename: &'a str,
    sha256: String,
    group: &'a str,
    sidecar: &'a str,
}

struct Plan<'a> {
    payload_dir: &'a str,
    payloads: Vec<Payload<'a>>,
}

impl Plan<'_> {
    fn write(
        &self,
        mut output: impl Write,
        mut notices: impl Write,
        include_model: bool,
    ) -> io::Result<()> {
        writeln!(output, "{}", self.payload_dir)?;
        for payload in &self.payloads {
            if payload.group == "local_model" && !include_model {
                writeln!(
                    notices,
                    "#2441 SKIP {}: local-model artifact ({}); use --include-model",
                    payload.id, payload.filename,
                )?;
                continue;
            }
            let required = u8::from(payload.group != "optional");
            writeln!(
                output,
                "{}|{}|{}|{}|{}|{}",
                payload.id,
                payload.filename,
                payload.sha256,
                required,
                payload.group,
                payload.sidecar,
            )?;
        }
        Ok(())
    }
}

fn plan<'a>(manifest: &'a Table, thirdparty: Option<&Table>) -> Result<Plan<'a>, String> {
    if manifest.get("version").and_then(Value::as_integer) != Some(1) {
        return Err("unsupported payload manifest version".into());
    }
    if field(manifest, "arch") != Ok("x86_64") || field(manifest, "os") != Ok("linux") {
        return Err("payload manifest does not describe the x86_64 Linux image".into());
    }
    let payload_dir = optional_field(manifest, "payload_dir")?;
    if !payload_dir.is_empty() && !safe_relative_dir(payload_dir) {
        return Err(format!("unsafe payload_dir {payload_dir:?}"));
    }
    let entries = manifest
        .get("payload")
        .and_then(Value::as_array)
        .filter(|entries| !entries.is_empty())
        .ok_or("manifest must declare at least one payload entry")?;
    let mut ids = HashSet::new();
    let mut filenames = HashSet::new();
    let mut payloads = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        let entry = entry
            .as_table()
            .ok_or_else(|| format!("payload[{index}] must be a table"))?;
        let id = field(entry, "id").map_err(|error| format!("payload[{index}]: {error}"))?;
        if !safe_name(id) || !ids.insert(id) {
            return Err(format!("invalid or duplicate payload id {id:?}"));
        }
        let payload =
            validate_entry(id, entry, thirdparty).map_err(|error| format!("{id}: {error}"))?;
        if !filenames.insert(payload.filename) {
            return Err(format!(
                "{id}: duplicate payload filename {:?}",
                payload.filename
            ));
        }
        payloads.push(payload);
    }
    Ok(Plan {
        payload_dir,
        payloads,
    })
}

fn validate_entry<'a>(
    id: &'a str,
    entry: &'a Table,
    thirdparty: Option<&Table>,
) -> Result<Payload<'a>, String> {
    let key = field(entry, "key")?;
    let section = field(entry, "section")?;
    let filename = field(entry, "filename")?;
    let sha256 = normalize_digest(field(entry, "sha256")?)?;
    let sidecar = optional_field(entry, "sha256_sidecar")?;
    let group = field(entry, "group")?;

    if key.is_empty() {
        return Err("missing checksum source key".into());
    }
    if !matches!(section, "components" | "models")
        || !matches!(group, "core" | "local_model" | "optional")
    {
        return Err("unknown section/group".into());
    }
    if !safe_name(filename) || filename == "SHA256SUMS.offline" {
        return Err(format!("unsafe filename {filename:?}"));
    }
    if !sidecar.is_empty() && !safe_name(sidecar) {
        return Err(format!("unsafe sidecar {sidecar:?}"));
    }
    if let Some(thirdparty) = thirdparty {
        let source = thirdparty
            .get(section)
            .and_then(Value::as_table)
            .and_then(|section| section.get(key))
            .and_then(Value::as_table)
            .ok_or_else(|| format!("{section}.{key} missing from the checksum source"))?;
        let pinned_filename = field(source, "filename")?;
        let pinned_sha256 = normalize_digest(optional_field(source, "sha256")?)?;
        if pinned_filename != filename {
            return Err(format!(
                "manifest filename {filename:?} differs from checksum source {pinned_filename:?}",
            ));
        }
        if pinned_sha256 != sha256 {
            return Err(format!(
                "manifest sha256 {sha256:?} differs from checksum source {pinned_sha256:?}",
            ));
        }
    }

    Ok(Payload {
        id,
        filename,
        sha256,
        group,
        sidecar,
    })
}

fn field<'a>(table: &'a Table, name: &str) -> Result<&'a str, String> {
    table
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{name} must be a string"))
}

fn optional_field<'a>(table: &'a Table, name: &str) -> Result<&'a str, String> {
    if table.contains_key(name) {
        field(table, name)
    } else {
        Ok("")
    }
}

fn safe_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphanumeric())
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

fn safe_relative_dir(directory: &str) -> bool {
    directory
        .chars()
        .all(|character| !character.is_control() && !matches!(character, '\\' | ':'))
        && Path::new(directory)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn normalize_digest(digest: &str) -> Result<String, String> {
    let digest = digest.trim();
    if digest.is_empty()
        || (digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
    {
        Ok(digest.to_ascii_lowercase())
    } else {
        Err(format!("malformed sha256 {digest:?}"))
    }
}

fn parse_toml(path: &Path, input: &str) -> Result<Table, String> {
    toml::from_str(input).map_err(|error| format!("cannot parse {}: {error}", path.display()))
}

fn run(manifest_path: &Path, thirdparty_path: &Path, include_model: bool) -> Result<(), String> {
    let manifest = fs::read_to_string(manifest_path)
        .map_err(|error| format!("cannot read {}: {error}", manifest_path.display()))?;
    let manifest = parse_toml(manifest_path, &manifest)?;
    let thirdparty = match fs::read_to_string(thirdparty_path) {
        Ok(input) => Some(parse_toml(thirdparty_path, &input)?),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            eprintln!(
                "#2441 NOTE: {} not found; manifest pins are not cross-checked",
                thirdparty_path.display()
            );
            None
        }
        Err(error) => {
            return Err(format!(
                "cannot read {}: {error}",
                thirdparty_path.display()
            ))
        }
    };
    plan(&manifest, thirdparty.as_ref())?
        .write(io::stdout().lock(), io::stderr().lock(), include_model)
        .map_err(|error| error.to_string())
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(manifest) = args.next().map(PathBuf::from) else {
        return usage();
    };
    let Some(thirdparty) = args.next().map(PathBuf::from) else {
        return usage();
    };
    let include_model = match args.next().as_deref() {
        None => false,
        Some(arg) if arg == "--include-model" => true,
        _ => return usage(),
    };
    if args.next().is_some() {
        return usage();
    }
    match run(&manifest, &thirdparty, include_model) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("usage: offline-payload MANIFEST THIRDPARTY [--include-model]");
    ExitCode::from(2)
}

#[cfg(test)]
#[path = "offline_payload/tests.rs"]
mod tests;
