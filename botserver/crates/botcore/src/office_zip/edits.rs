//! The edit list a package rebuild applies (#3266, #2041).
//!
//! An entry is named by part, so a package is described by what changed in it —
//! not by a rewritten model of the whole file. Everything not named here is
//! copied as raw compressed data by [`crate::office_zip::rewrite_package_editing`].

/// The entries a package rebuild may touch: replace, drop or add.
#[derive(Debug, Default)]
pub struct PackageEdits {
    replace: Vec<(String, Vec<u8>)>,
    remove: Vec<String>,
    add: Vec<(String, Vec<u8>)>,
}

impl PackageEdits {
    pub fn new() -> Self {
        Self::default()
    }

    /// Rewrites one existing entry, keeping its compression, timestamp and mode.
    pub fn put(&mut self, part: &str, bytes: Vec<u8>) {
        self.replace.push((part.to_string(), bytes));
    }

    /// Drops one entry (and, for a slide, its relationship part).
    pub fn remove(&mut self, part: &str) {
        self.remove.push(part.to_string());
    }

    /// Appends an entry the package did not have (a fresh slide part).
    pub fn add(&mut self, part: &str, bytes: Vec<u8>) {
        self.add.push((part.to_string(), bytes));
    }

    /// Whether the package would come back unchanged.
    pub fn is_empty(&self) -> bool {
        self.replace.is_empty() && self.remove.is_empty() && self.add.is_empty()
    }

    /// The bytes that replace `name`, if it is a target.
    pub(crate) fn replacement(&self, name: &str) -> Option<&[u8]> {
        self.replace
            .iter()
            .find(|(part, _)| part == name)
            .map(|(_, bytes)| bytes.as_slice())
    }

    /// Whether `name` was deleted.
    pub(crate) fn drops(&self, name: &str) -> bool {
        self.remove.iter().any(|part| part == name)
    }

    /// The entries to append, in the order the caller added them.
    pub(crate) fn added(&self) -> &[(String, Vec<u8>)] {
        &self.add
    }
}
