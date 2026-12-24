//! P08 — the preview's output filename must equal the bounded filename the
//! HTTP download disposition advertises for the same regenerated XML copy.

use crate::export::sanitize_filename;

pub fn export_download_filename(project_name: &str, extension: &str) -> String {
    let extension = extension.trim_start_matches('.');
    let candidate = format!("{}.{}", sanitize_filename(project_name), extension);
    if candidate.len() > 255 {
        if (1..=16).contains(&extension.len())
            && extension.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return format!("download.{extension}");
        }
        return "download".to_string();
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_filename_matches_the_bounded_disposition() {
        assert_eq!(
            export_download_filename("Migration & rollout", "xml"),
            "Migration---rollout.xml"
        );
        assert_eq!(export_download_filename("   ", "xml"), "project.xml");
        assert_eq!(export_download_filename("Plan", ".csv"), "Plan.csv");
        let long = "A".repeat(300);
        assert_eq!(export_download_filename(&long, "xml"), "download.xml");
        assert_eq!(export_download_filename(&long, "xlsx"), "download.xlsx");
        assert_eq!(export_download_filename(&long, ""), "download");
    }
}
