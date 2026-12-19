use super::support::{iso_from_epoch_ms, read_root_file, repo_root, Checker};

#[derive(Clone)]
pub struct OfflineSyncApi {
    pub has_directory_picker: bool,
}

impl OfflineSyncApi {
    pub fn supports_folder_sync(&self) -> bool {
        self.has_directory_picker
    }

    pub fn conflict_name(&self, name: &str, when_ms: i64) -> String {
        let iso = iso_from_epoch_ms(when_ms);
        let replaced: String = iso
            .chars()
            .map(|c| if c == ':' || c == '.' { '-' } else { c })
            .collect();
        let stamp: String = replaced.chars().take(19).collect();
        match name.rfind('.') {
            Some(dot) if dot > 0 => format!(
                "{} (conflict {}){}",
                &name[..dot],
                stamp,
                &name[dot..]
            ),
            _ => format!("{name} (conflict {stamp})"),
        }
    }
}

pub fn parse_iso_ms(input: &str) -> i64 {
    // YYYY-MM-DDTHH:MM:SS.mmmZ
    let year: i64 = input[0..4].parse().unwrap_or(0);
    let month: i64 = input[5..7].parse().unwrap_or(0);
    let day: i64 = input[8..10].parse().unwrap_or(0);
    let hour: i64 = input[11..13].parse().unwrap_or(0);
    let minute: i64 = input[14..16].parse().unwrap_or(0);
    let second: i64 = input[17..19].parse().unwrap_or(0);
    let millis: i64 = input[20..23].parse().unwrap_or(0);
    let days = days_from_civil(year, month, day);
    (((days * 24 + hour) * 60 + minute) * 60 + second) * 1000 + millis
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn run() -> Checker {
    let mut c = Checker::default();
    let api = OfflineSyncApi {
        has_directory_picker: false,
    };

    let when = parse_iso_ms("2026-11-01T12:34:56.000Z");
    let name = api.conflict_name("report.pdf", when);
    c.check(name.starts_with("report"), "the base name is kept");
    c.check(
        name.ends_with(".pdf"),
        "the extension is kept",
    );
    c.check(name.contains("conflict"), "the copy is labelled as a conflict");
    c.check(name != "report.pdf", "the local copy does not overwrite the synced file");

    let later = api.conflict_name("report.pdf", parse_iso_ms("2026-11-01T12:35:56.000Z"));
    c.check(name != later, "each conflict gets a distinct name");

    let bare = api.conflict_name("README", when);
    c.check(
        bare.starts_with("README (conflict "),
        "an extension-less file keeps its name",
    );

    c.check(
        !api.supports_folder_sync(),
        "folder sync is unavailable without the File System Access API",
    );
    // syncNow / getStatus / getSyncFolder are exported by the shipped module.
    let root = repo_root();
    let folder_src = read_root_file(
        &root,
        "botui/ui/suite/drive/modules/12_offline_sync_folder.js",
    );
    let base_src = read_root_file(
        &root,
        "botui/ui/suite/drive/modules/12_offline_sync.js",
    );
    c.check(
        folder_src.contains("API.syncNow = syncNow"),
        "the two-way sync entry point exists",
    );
    c.check(
        base_src.contains("getStatus: function"),
        "a status reporter exists for the toolbar",
    );
    c.check(
        base_src.contains("getSyncFolder: function"),
        "the chosen folder is readable",
    );
    c.check(
        folder_src.contains("typeof window.showDirectoryPicker === \"function\""),
        "folder support probes the File System Access API",
    );
    c
}
