use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const SETTINGS: &str = "/botui/ui/suite/settings";
pub(super) const TEST: &str = "/botui/ui/suite/tests/webtest-settings-model-key.js";
pub(super) const MODULES: [&str; 2] = [
    "/botui/ui/suite/settings/settings-model.js",
    "/botui/ui/suite/settings/settings-model-tuning.js",
];
const FIXED_INPUTS: [&str; 4] = [
    TEST,
    "/botui/ui/suite/settings/partials/12_model.html",
    "/botserver/crates/botsettings/src/model_config/mod.rs",
    "/botserver/src/main_module/routes/bot_tree/handle_bot_config_get.rs",
];
const MAX_ENTRIES: usize = 512;
const FILE_LIMIT: u64 = 256 * 1024;
const TOTAL_LIMIT: usize = 4 * 1024 * 1024;

pub(super) struct Inputs {
    pub(super) files: BTreeMap<String, String>,
    pub(super) settings_names: Vec<String>,
}

impl Inputs {
    pub(super) fn load(root: &Path) -> Result<Self, String> {
        let root = root
            .canonicalize()
            .map_err(|_| "could not resolve the repository root")?;
        let mut files = BTreeMap::new();
        let mut bytes = 0;
        for name in FIXED_INPUTS {
            let text = read(&root, name, &mut bytes).map_err(|error| format!("{name}: {error}"))?;
            files.insert(name.to_owned(), text);
        }

        // The Node test also inspects every top-level Settings .js file for the
        // plain bot-config endpoint. These sources are available as data only.
        let directory = checked_path(&root, SETTINGS)?;
        let entries =
            fs::read_dir(directory).map_err(|_| "could not read the Settings directory")?;
        let mut settings_names = Vec::new();
        for (index, entry) in entries.enumerate() {
            if index >= MAX_ENTRIES {
                return Err("Settings directory exceeded its entry limit".into());
            }
            let entry = entry.map_err(|_| "could not read a Settings directory entry")?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Settings directory contains a filename that is not UTF-8")?;
            if name.ends_with(".js") {
                let path = format!("{SETTINGS}/{name}");
                let text = read(&root, &path, &mut bytes)?;
                files.insert(path, text);
                settings_names.push(name);
            }
        }
        settings_names.sort_unstable();
        Ok(Self {
            files,
            settings_names,
        })
    }

    pub(super) fn source(&self, name: &str) -> Result<&str, String> {
        self.files
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("missing required Settings input {name}"))
    }
}

fn checked_path(root: &Path, name: &str) -> Result<PathBuf, String> {
    let relative = name
        .strip_prefix('/')
        .ok_or("invalid Settings source path")?;
    let path = root.join(relative);
    let resolved = path
        .canonicalize()
        .map_err(|_| "could not resolve a Settings input")?;
    if resolved != path || !resolved.starts_with(root) {
        return Err("Settings input is outside the allowed repository path".into());
    }
    Ok(path)
}

fn read(root: &Path, name: &str, total: &mut usize) -> Result<String, String> {
    let path = checked_path(root, name)?;
    let metadata = fs::symlink_metadata(&path).map_err(|_| "could not inspect a Settings input")?;
    if !metadata.is_file() || metadata.len() > FILE_LIMIT {
        return Err("Settings input is not a regular file within the size limit".into());
    }
    let mut data = Vec::new();
    File::open(path)
        .map_err(|_| "could not open a Settings input")?
        .take(FILE_LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| "could not read a Settings input")?;
    *total += data.len();
    if data.len() as u64 > FILE_LIMIT || *total > TOTAL_LIMIT {
        return Err("Settings inputs exceeded their byte limit".into());
    }
    String::from_utf8(data).map_err(|_| "Settings input is not UTF-8".into())
}
