//! Opening a `.mpp` and getting at the streams inside it.
//!
//! A `.mpp` is an OLE Compound File: a little filesystem of "storages"
//! (directories) and "streams" (files). That outer container is documented
//! (MS-CFB) and handled by the `cfb` crate. What sits *inside* is Microsoft's
//! own undocumented layout, which is what this module and its siblings work
//! through.
//!
//! Two facts about the container decide everything that follows:
//!
//! * `\x01CompObj` in the root carries a format string, `MSProject.MPPxx`,
//!   which says which generation of the layout the file uses.
//! * The project data lives under a storage whose name is a right-aligned
//!   number in a fixed width field, so MPP14 keeps its data in `/   114`.
//!
//! Password-protected files additionally have their streams obfuscated with a
//! single-byte XOR derived from a code in the root properties.

use std::io::{Read, Seek};

use crate::MppError;

/// Storage holding project data, per file generation.
const ROOT_MPP14: &str = crate::layout::ROOT;

/// Keys in the root properties table.
const KEY_PASSWORD_FLAG: u32 = 893_386_752;
const KEY_PASSWORD_HASH: u32 = 893_386_756;
const KEY_ENCRYPTION_CODE: u32 = 893_386_759;

/// Set in the password flag when the file needs a password to *read*.
const FLAG_READ_PASSWORD: u8 = 0x01;

/// Which generation of the format a file uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generation {
    /// Project 2010 and later. The only one this reader understands.
    Mpp14,
    /// Project 2007.
    Mpp12,
    /// Project 2000 to 2003.
    Mpp9,
    /// Project 98.
    Mpp8,
    Unknown,
}

impl Generation {
    fn from_format(format: &str) -> Self {
        match format {
            "MSProject.MPP14" => Generation::Mpp14,
            "MSProject.MPP12" => Generation::Mpp12,
            "MSProject.MPP9" => Generation::Mpp9,
            "MSProject.MPP8" => Generation::Mpp8,
            _ => Generation::Unknown,
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Generation::Mpp14 => "MPP14 (Project 2010 and later)",
            Generation::Mpp12 => "MPP12 (Project 2007)",
            Generation::Mpp9 => "MPP9 (Project 2000 to 2003)",
            Generation::Mpp8 => "MPP8 (Project 98)",
            Generation::Unknown => "an unrecognised generation",
        }
    }

    fn root(self) -> Option<&'static str> {
        match self {
            Generation::Mpp14 => Some(ROOT_MPP14),
            _ => None,
        }
    }
}

pub struct Container<F> {
    file: cfb::CompoundFile<F>,
    root: &'static str,
    pub generation: Generation,
    /// The application string from `\x01CompObj`, for reporting.
    pub written_by: String,
    /// Single byte XOR applied to obfuscated streams; zero when not protected.
    mask: u8,
}

impl<F: Read + Seek> Container<F> {
    pub fn open(inner: F) -> Result<Self, MppError> {
        let mut file = cfb::CompoundFile::open(inner)
            .map_err(|e| MppError::NotCompound(e.to_string()))?;

        let (written_by, format) = read_comp_obj(&mut file);
        let mut generation = Generation::from_format(&format);

        // Some files have an unreadable or unexpected CompObj. The storage the
        // data sits in names the generation just as definitively, so fall back
        // to that rather than turning a readable file away.
        if generation == Generation::Unknown && file.is_storage(ROOT_MPP14) {
            generation = Generation::Mpp14;
        }

        let Some(root) = generation.root() else {
            return Err(MppError::UnsupportedGeneration {
                found: generation.describe().to_string(),
            });
        };
        if !file.is_storage(root) {
            return Err(MppError::Malformed(format!(
                "the file claims to be {} but has no {root} storage",
                generation.describe()
            )));
        }

        let mut container = Container {
            file,
            root,
            generation,
            written_by,
            mask: 0,
        };
        container.mask = container.read_protection()?;
        Ok(container)
    }

    /// Read the root properties to find out whether the file is protected, and
    /// with which obfuscation byte.
    fn read_protection(&mut self) -> Result<u8, MppError> {
        // Project 2016 names the stream `Props14`. Earlier versions of this
        // reader looked for `Props114`, after the storage, so that name is
        // still accepted.
        let legacy = format!("/Props{}", self.root.trim_start_matches(['/', ' ']));
        let Some(bytes) = [crate::layout::ROOT_PROPS, legacy.as_str()]
            .iter()
            .find_map(|name| self.raw_stream(name).ok())
        else {
            // No properties stream at all means nothing is obfuscated.
            return Ok(0);
        };
        let props = crate::blocks::Props::parse(&bytes);

        let flag = props.byte(KEY_PASSWORD_FLAG).unwrap_or(0);
        let has_hash = props
            .bytes(KEY_PASSWORD_HASH)
            .is_some_and(|h| h.iter().any(|b| *b != 0));

        // Both halves are required, and the hash is the half that decides.
        // A file with the flag set and a hash of nothing but zeroes is read as
        // one where protection was turned on and then off again, leaving the
        // flag behind with no secret under it, so it opens.
        //
        // This is a decision rather than a discovery. What Project does with
        // such a file has not been established, and it is recorded here so
        // that anybody who does establish it can see what was assumed. The
        // stakes are small: the obfuscation is a single byte exclusive or, so
        // nothing here is keeping a determined reader out of anything.
        if flag & FLAG_READ_PASSWORD != 0 && has_hash {
            return Err(MppError::PasswordProtected);
        }

        // Obfuscation is only applied when some protection is set.
        if flag == 0 {
            return Ok(0);
        }
        Ok(props.byte(KEY_ENCRYPTION_CODE).unwrap_or(0))
    }

    /// A stream exactly as stored.
    pub fn raw_stream(&mut self, path: &str) -> Result<Vec<u8>, MppError> {
        let mut stream = self
            .file
            .open_stream(path)
            .map_err(|_| MppError::MissingStream(path.to_string()))?;
        let mut bytes = Vec::new();
        stream
            .read_to_end(&mut bytes)
            .map_err(|e| MppError::Malformed(format!("reading {path}: {e}")))?;
        Ok(bytes)
    }

    /// A stream under the project storage, with any obfuscation undone.
    pub fn stream(&mut self, relative: &str) -> Result<Vec<u8>, MppError> {
        let path = format!("{}/{relative}", self.root);
        let mut bytes = self.raw_stream(&path)?;
        if self.mask != 0 {
            for byte in &mut bytes {
                *byte ^= self.mask;
            }
        }
        Ok(bytes)
    }

    /// Whether a storage exists under the project storage.
    pub fn has(&self, relative: &str) -> bool {
        let path = format!("{}/{relative}", self.root);
        self.file.is_storage(&path) || self.file.is_stream(&path)
    }

    /// The project's own properties table.
    /// The major version of Project that wrote the file, from the application
    /// name in `CompObj` ("Microsoft.Project 14.0" is 14).
    ///
    /// Some record layouts moved between releases of this same generation, so
    /// a reader that wants to stay right on both sides of that change has to
    /// know which release it is holding. The format string cannot answer it:
    /// `MSProject.MPP14` covers Project 2010 and everything after it, so every
    /// file this reader opens carries the same one. The application name is
    /// the only thing left that distinguishes them.
    ///
    /// When the name says nothing useful, 14 is the safe floor: it is the
    /// oldest release that writes this generation, so a file that will not say
    /// is read as the oldest layout rather than the newest.
    pub fn application_version(&self) -> u32 {
        major_version_in(&self.written_by).unwrap_or(14)
    }

    pub fn project_props(&mut self) -> Result<crate::blocks::Props, MppError> {
        let bytes = self.stream("Props")?;
        Ok(crate::blocks::Props::parse(&bytes))
    }
}

/// The first number in an application name that could be a major version.
///
/// The name is a marketing string rather than a field, and it is read only for
/// the number in it, so the number has to be recognised rather than assumed.
/// Taking the first run of digits is wrong in both directions: a name branded
/// with a year yields the year, and any digit that happens to sit before the
/// version yields itself.
///
/// ```text
///   "Microsoft.Project 16.0"          16     the version
///   "Microsoft Office Project 2007"   2007   a year, not a version
///   "Microsoft Project"               none   nothing to go on
/// ```
///
/// So a run of digits is believed only when it could be a major version at
/// all. Project's are small, and the bound is left far wider than any release
/// needs so that a future one is read rather than thrown away, while still
/// being narrow enough that no four digit year can pass through it.
fn major_version_in(name: &str) -> Option<u32> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.parse::<u32>().ok())
        .find(|value| (1..=99).contains(value))
}

/// Pull the application and format strings out of `\x01CompObj`.
///
/// After a 28 byte header (a small preamble and a class identifier) the stream
/// holds length-prefixed ANSI strings. A file written by Project 2016 carries
/// three of them:
///
/// ```text
/// "Microsoft.Project 16.0"    the user-facing application name
/// "MSProject.MPP14"           the format, which is what identifies the layout
/// "MSProject.Project.9"       the OLE program identifier
/// ```
///
/// The format is therefore not simply the first or the last string, so it is
/// picked out by its prefix. A stream that does not parse yields empty strings
/// rather than failing, leaving the caller to fall back on other evidence.
fn read_comp_obj<F: Read + Seek>(file: &mut cfb::CompoundFile<F>) -> (String, String) {
    let Ok(mut stream) = file.open_stream("/\u{1}CompObj") else {
        return (String::new(), String::new());
    };
    let mut bytes = Vec::new();
    if stream.read_to_end(&mut bytes).is_err() {
        return (String::new(), String::new());
    }

    // The strings begin after a 28 byte header.
    let mut at = 28usize;
    let mut found = Vec::new();
    while found.len() < 6 && at + 4 <= bytes.len() {
        let length = u32::from_le_bytes([
            bytes[at],
            bytes[at + 1],
            bytes[at + 2],
            bytes[at + 3],
        ]) as usize;
        at += 4;
        // A wild length means the header assumption did not hold here.
        if length == 0 || length > 512 || at + length > bytes.len() {
            break;
        }
        let text = String::from_utf8_lossy(&bytes[at..at + length])
            .trim_end_matches('\0')
            .to_string();
        found.push(text);
        at += length;
    }

    let application = found.first().cloned().unwrap_or_default();
    let format = found
        .iter()
        .find(|text| text.starts_with("MSProject.MPP"))
        .or_else(|| found.last())
        .cloned()
        .unwrap_or_default();
    (application, format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_read_from_the_name_and_a_year_is_not() {
        assert_eq!(major_version_in("Microsoft.Project 16.0"), Some(16));
        assert_eq!(major_version_in("Microsoft.Project 14.0"), Some(14));
        assert_eq!(major_version_in("Microsoft Project 4.0"), Some(4));

        // The failure this exists to prevent: a branded year read as a
        // version. Project 2007 is version 12, and 2007 is not a version at
        // all, so the name has to yield nothing rather than yield a number.
        assert_eq!(major_version_in("Microsoft Office Project 2007"), None);
        assert_eq!(major_version_in("Microsoft Office Project 2003"), None);

        // A name carrying both says the version, not the year, whichever
        // comes first in it.
        assert_eq!(major_version_in("Microsoft Office Project 2010 (14.0)"), Some(14));

        // Nothing to go on at all, which is the commonest case in older files.
        assert_eq!(major_version_in("Microsoft Project"), None);
        assert_eq!(major_version_in(""), None);
    }

    #[test]
    fn generations_are_recognised_by_their_format_string() {
        assert_eq!(
            Generation::from_format("MSProject.MPP14"),
            Generation::Mpp14
        );
        assert_eq!(Generation::from_format("MSProject.MPP9"), Generation::Mpp9);
        assert_eq!(Generation::from_format("Excel.Sheet.8"), Generation::Unknown);
    }

    #[test]
    fn only_the_supported_generation_has_a_storage_to_read() {
        assert_eq!(Generation::Mpp14.root(), Some(ROOT_MPP14));
        assert!(Generation::Mpp9.root().is_none());
        assert!(Generation::Unknown.root().is_none());
    }

    #[test]
    fn every_generation_can_describe_itself() {
        for generation in [
            Generation::Mpp14,
            Generation::Mpp12,
            Generation::Mpp9,
            Generation::Mpp8,
            Generation::Unknown,
        ] {
            assert!(!generation.describe().is_empty());
        }
    }

    #[test]
    fn something_that_is_not_a_compound_file_is_refused() {
        let bytes = std::io::Cursor::new(b"plainly not a compound file".to_vec());
        match Container::open(bytes) {
            Err(MppError::NotCompound(_)) => {}
            Err(other) => panic!("expected a container error, got {other}"),
            Ok(_) => panic!("random bytes must not open as a project file"),
        }
    }
}
