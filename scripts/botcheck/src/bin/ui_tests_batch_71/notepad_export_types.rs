
pub const INDEX_KEY: &str = "gb-notepad-index:anonymous";
pub const LAST_KEY: &str = "gb-notepad-last:anonymous";
pub const CARET_KEY: &str = "gb-notepad-caret:anonymous";
pub const ARTICLE: &str = "Turno manhã";
pub const OTHER_NOTE: &str = "Outra nota";
pub const NOTE_TEXT: &str = "Linha um café\nSegunda linha 🚀  \nTerceira linha";
pub const MIDDLE: &str = "Segunda linha 🚀  ";

pub const EXPORT_KEYS: [&str; 12] = [
    "notepad-export",
    "notepad-export-scope",
    "notepad-export-entire",
    "notepad-export-selected",
    "notepad-export-filename",
    "notepad-export-summary",
    "notepad-export-download",
    "notepad-export-done",
    "notepad-export-empty-selection",
    "notepad-export-unsupported",
    "notepad-export-manual",
    "notepad-name-exists",
];

#[derive(Clone, Debug)]
pub struct NotepadOptions {
    pub prompt_name: Option<String>,
    pub no_object_url: bool,
}

impl Default for NotepadOptions {
    fn default() -> Self {
        Self {
            prompt_name: None,
            no_object_url: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Blob {
    pub text: String,
    pub mime: String,
}

#[derive(Clone, Debug)]
pub struct CreatedUrl {
    pub url: String,
    pub blob: Blob,
}

#[derive(Clone, Debug)]
pub struct Anchor {
    pub href: String,
    pub download: String,
    pub rel: String,
}

