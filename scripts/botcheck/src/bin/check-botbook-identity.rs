//! Check tracked BotBook prose for retired product identity (#3274).

#[path = "../process.rs"]
pub mod process;
mod text_guard_support;

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use text_guard_support::{is_space, line_breaks};

const BOTBOOK: &str = "botbook";
// The shipped bundle ID identifies installed desktop packages during upgrades.
const LEGACY_BUNDLE_ID: &str = "br.com.pragmatismo.botapp";
const SELF_TESTS: [(&str, bool); 4] = [
    (
        "the Pragmatismo Inovações team publishes General Bots",
        false,
    ),
    ("contact support@generalbots.org", true),
    ("<key>br.com.pragmatismo.botapp</key>", true),
    (
        "deploy as user pragmatismo on chat.pragmatismo.com.br",
        false,
    ),
];

struct Guard {
    lines: Regex,
    legacy_identity: Regex,
}

impl Guard {
    fn new() -> Result<Self, regex::Error> {
        Ok(Self {
            lines: line_breaks()?,
            // Python re.IGNORECASE matches dotted and dotless I as well.
            legacy_identity: Regex::new(r"(?i)pragmat[iİı]smo")?,
        })
    }

    fn scan_text(&self, text: &str) -> Vec<(usize, String)> {
        let mut findings = Vec::new();
        for (index, line) in self.lines.split(text).enumerate() {
            let cleaned = line.replace(LEGACY_BUNDLE_ID, "");
            for found in self.legacy_identity.find_iter(&cleaned) {
                let start = cleaned[..found.start()]
                    .char_indices()
                    .rev()
                    .nth(29)
                    .map_or(0, |(position, _)| position);
                let end = cleaned[found.end()..]
                    .char_indices()
                    .nth(30)
                    .map_or(cleaned.len(), |(position, _)| found.end() + position);
                findings.push((
                    index + 1,
                    cleaned[start..end].trim_matches(is_space).to_owned(),
                ));
            }
        }
        findings
    }

    fn scan_file(&self, root: &Path, path: &Path) -> usize {
        let source = match fs::read_to_string(root.join(path)) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("skip {}: {error}", path.display());
                return 0;
            }
        };
        let findings = self.scan_text(&source);
        for (number, excerpt) in &findings {
            println!("{}:{number}: {excerpt}", path.display());
        }
        findings.len()
    }

    fn self_test(&self) -> ExitCode {
        let mut passed = true;
        for (text, tolerated) in SELF_TESTS {
            let ok = self.scan_text(text).is_empty() == tolerated;
            let status = if ok { "ok  " } else { "FAIL" };
            println!("{status} '{text}'");
            passed &= ok;
        }
        if passed {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }
}

fn tracked_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    process::SafeCommand::Paths.paths(root).map(|paths| {
        paths
            .into_iter()
            .map(PathBuf::from)
            .filter(|path| tracked_botbook_file(path))
            .collect()
    })
}

fn tracked_botbook_file(path: &Path) -> bool {
    path.starts_with(BOTBOOK)
        && matches!(
            path.extension().and_then(|ext| ext.to_str()),
            Some("md" | "json" | "astro" | "svg" | "js" | "yml")
        )
}

fn run(root: &Path, guard: &Guard) -> Result<ExitCode, String> {
    let files = tracked_files(root)?;
    if files.is_empty() && !root.join(BOTBOOK).is_dir() {
        println!("check_botbook_identity: no botbook/ in this checkout");
        return Ok(ExitCode::SUCCESS);
    }
    let total: usize = files.iter().map(|path| guard.scan_file(root, path)).sum();
    if total != 0 {
        println!("check_botbook_identity: FAIL — {total} old-identity reference(s); use General Bots / GeneralBots.org / info@generalbots.org");
        Ok(ExitCode::FAILURE)
    } else {
        println!(
            "check_botbook_identity: OK — {} file(s), 0 references",
            files.len()
        );
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    let result = Guard::new()
        .map_err(|error| error.to_string())
        .and_then(|guard| {
            if env::args_os().skip(1).any(|arg| arg == "--self-test") {
                Ok(guard.self_test())
            } else {
                run(Path::new("."), &guard)
            }
        });
    match result {
        Ok(status) => status,
        Err(error) => {
            eprintln!("check_botbook_identity: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_original_tolerance_cases() -> Result<(), regex::Error> {
        let guard = Guard::new()?;
        for (text, tolerated) in SELF_TESTS {
            assert_eq!(guard.scan_text(text).is_empty(), tolerated, "{text}");
        }
        assert_eq!(guard.scan_text("br.com.PRAGMATISMO.botapp").len(), 1);
        assert_eq!(
            guard
                .scan_text("<key>br.com.pragmatismo.botapp</key> Pragmatismo")
                .len(),
            1
        );
        Ok(())
    }

    #[test]
    fn reports_each_match_with_unicode_context_and_line_number() -> Result<(), regex::Error> {
        let guard = Guard::new()?;
        let source = format!("General Bots\r\n{}PRAGMATİSMO{}\u{85} deploy as user pragmatismo on chat.pragmatismo.com.br ", "é".repeat(35), "💡".repeat(35));
        let findings = guard.scan_text(&source);
        assert_eq!(
            findings,
            [
                (
                    2,
                    format!("{}PRAGMATİSMO{}", "é".repeat(30), "💡".repeat(30))
                ),
                (
                    3,
                    "deploy as user pragmatismo on chat.pragmatismo.com.br".into()
                ),
                (3, "y as user pragmatismo on chat.pragmatismo.com.br".into()),
            ]
        );
        Ok(())
    }

    #[test]
    fn limits_scope_to_botbook_source_extensions() {
        for path in [
            "botbook/SUMMARY.md",
            "botbook/site/content with spaces.json",
            "botbook/Edição/guide.svg",
            "botbook/site/page.astro",
            "botbook/site/site.js",
            "botbook/meta.yml",
        ] {
            assert!(tracked_botbook_file(Path::new(path)), "{path}");
        }
        for path in [
            "botbook/guide.MD",
            "botbook/style.css",
            "botbook/config.yaml",
            "botbook-old/SUMMARY.md",
            "docs/notes.md",
        ] {
            assert!(!tracked_botbook_file(Path::new(path)), "{path}");
        }
    }
}
