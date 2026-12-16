use std::cell::Cell;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_READS: usize = 128;
const MAX_FILE: u64 = 2 * 1024 * 1024;
const MAX_TOTAL: u64 = 8 * 1024 * 1024;

pub(super) struct Fixtures {
    suite: PathBuf,
    reads: Cell<usize>,
    bytes: Cell<u64>,
}

impl Fixtures {
    pub(super) fn new(root: &Path) -> Result<Self, String> {
        let mut suite = root.to_path_buf();
        for name in ["botui", "ui", "suite"] {
            suite.push(name);
            let metadata = fs::symlink_metadata(&suite).map_err(|error| error.to_string())?;
            if !metadata.is_dir() || metadata.is_symlink() {
                return Err(format!(
                    "suite fixture root contains an invalid directory: {name}"
                ));
            }
        }
        Ok(Self {
            suite,
            reads: Cell::new(0),
            bytes: Cell::new(0),
        })
    }

    pub(super) fn read(&self, path: &str) -> Result<String, String> {
        let relative = path
            .strip_prefix("/botcheck-suite/")
            .ok_or_else(|| "fixture must be below botui/ui/suite".to_owned())?;
        if self.reads.get() >= MAX_READS || self.bytes.get() >= MAX_TOTAL {
            return Err("suite fixture read budget exhausted".to_owned());
        }
        self.reads.set(self.reads.get() + 1);

        let mut file = self.suite.clone();
        let mut components = relative.split('/').peekable();
        while let Some(name) = components.next() {
            if matches!(name, "" | "." | "..") || name.contains(['\\', ':', '\0']) {
                return Err(format!("invalid suite fixture: {relative}"));
            }
            file.push(name);
            let metadata = fs::symlink_metadata(&file)
                .map_err(|error| format!("suite fixture {relative}: {error}"))?;
            let expected_kind = if components.peek().is_some() {
                metadata.is_dir()
            } else {
                metadata.is_file()
            };
            if metadata.is_symlink() || !expected_kind {
                return Err(format!("invalid suite fixture: {relative}"));
            }
        }

        let limit = MAX_FILE.min(MAX_TOTAL - self.bytes.get());
        let mut buffer = Vec::new();
        File::open(file)
            .and_then(|file| file.take(limit + 1).read_to_end(&mut buffer))
            .map_err(|error| format!("suite fixture {relative}: {error}"))?;
        if buffer.len() as u64 > limit {
            return Err(format!("suite fixture exceeds the size limit: {relative}"));
        }
        self.bytes.set(self.bytes.get() + buffer.len() as u64);
        Ok(String::from_utf8_lossy(&buffer).into_owned())
    }
}
