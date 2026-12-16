//! Shared guard types, service table and violation helpers.

use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const SERVICES: [(&str, &[u32]); 17] = [
    ("botserver", &[8080, 5858]),
    ("suite", &[3000]),
    ("cloud", &[4000]),
    ("login", &[5000]),
    ("forgejo", &[4747]),
    ("alm", &[4747]),
    ("coredns", &[53]),
    ("postgres", &[5432]),
    ("postgresql", &[5432]),
    ("valkey", &[6379]),
    ("redis", &[6379]),
    ("otterio", &[9000, 9100]),
    ("vault", &[8200]),
    ("qdrant", &[6333]),
    ("livekit", &[7880]),
    ("caddy", &[80, 443]),
    ("stalwart", &[25, 465, 587, 993]),
];
pub(crate) const ANCHORED_SERVICES: [&str; 6] = ["botserver", "suite", "cloud", "login", "forgejo", "alm"];
pub(crate) const PRODUCT_MAJORS: [&str; 2] = ["6", "7"];
pub(crate) const ALLOWED_ORPHANS: [&str; 2] = ["README.md", "SUMMARY.md"];

pub(crate) fn services_for(name: &str) -> Option<&'static [u32]> {
    SERVICES
        .iter()
        .find(|(service, _)| *service == name)
        .map(|(_, ports)| *ports)
}

pub(crate) fn sorted_ports(name: &str) -> String {
    let mut ports = services_for(name).unwrap_or(&[]).to_vec();
    ports.sort_unstable();
    let parts: Vec<String> = ports.iter().map(u32::to_string).collect();
    format!("[{}]", parts.join(", "))
}

#[derive(Clone, Debug)]
pub(crate) struct Violation {
    pub(crate) kind: String,
    pub(crate) path: String,
    pub(crate) line: usize,
    pub(crate) detail: String,
    pub(crate) message: String,
}

pub(crate) type ViolationKey = (String, String, String);

impl Violation {
    pub(crate) fn key(&self) -> ViolationKey {
        (self.kind.clone(), self.path.clone(), self.detail.clone())
    }

    pub(crate) fn render(&self) -> String {
        format!("{}:{}: {} {}", self.path, self.line, self.kind, self.message)
    }
}

pub(crate) fn violation(kind: &str, path: &str, line: usize, detail: &str, message: impl Into<String>) -> Violation {
    Violation {
        kind: kind.to_owned(),
        path: path.to_owned(),
        line,
        detail: detail.to_owned(),
        message: message.into(),
    }
}

pub(crate) fn page_files(book: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect_pages(book, &mut found);
    found.sort();
    found
}

fn collect_pages(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_pages(&path, out);
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext == "md")
        {
            out.push(path);
        }
    }
}
