//! Shared vocabulary and safe-reference helpers for #4166 release evidence.

pub const SCHEMA: &str = "generalbots.release-evidence/1.0";
pub const EXAMPLE_PATH: &str = "security/assurance/release-evidence.example.json";
pub const SCHEMA_PATH: &str = "security/assurance/release-evidence.schema.json";
pub const FIXTURES_DIR: &str = "security/assurance/fixtures";
pub const FIXTURE_OUTPUT_PATH: &str = "security/assurance/release-evidence.fixture-output.txt";
pub const RELEASE_WORKFLOW: &str = ".github/workflows/release.yml";
pub const PROVENANCE_WORKFLOW: &str = ".github/workflows/release-provenance.yml";
pub const MOBILE_WORKFLOW: &str = ".github/workflows/mobile-artifacts.yml";
pub const OPERATOR_GUIDE: &str = "botbook/src/09-security/signed-releases-provenance.md";
pub const SECURITY_POLICY: &str = "SECURITY.md";
pub const SECURITY_AUDITING: &str = "botbook/src/12-ecosystem-reference/security-auditing.md";

pub const CHECKS: [&str; 6] = [
    "checksum",
    "tested_build",
    "artifact_signature",
    "provenance",
    "sbom",
    "native_platform_signing",
];
pub const STATES: [&str; 5] = [
    "verified",
    "failed",
    "pending",
    "unavailable",
    "out_of_scope",
];
pub const CHANNELS: [&str; 3] = ["product", "mobile", "other"];
pub const CONCLUSIONS: [&str; 6] = [
    "success",
    "failure",
    "cancelled",
    "skipped",
    "in_progress",
    "unknown",
];
pub const RECORD_KEYS: [&str; 11] = [
    "schema",
    "sample",
    "channel",
    "release_tag",
    "source_commit",
    "repository",
    "ref",
    "build_run",
    "verifier_run",
    "expected_assets",
    "assets",
];
pub const RUN_KEYS: [&str; 5] = [
    "workflow",
    "run_id",
    "run_attempt",
    "job",
    "conclusion",
];
pub const EXPECTED_KEYS: [&str; 5] = ["name", "platform", "architecture", "required", "reason"];
pub const ASSET_KEYS: [&str; 6] = [
    "name",
    "platform",
    "architecture",
    "produced",
    "sha256",
    "checks",
];
pub const CHECK_KEYS: [&str; 3] = ["state", "reason", "reference"];

pub fn is_lower_hex(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn is_hex40(text: &str) -> bool {
    is_lower_hex(text, 40)
}

pub fn is_hex64(text: &str) -> bool {
    is_lower_hex(text, 64)
}

pub fn is_release_tag(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('v') else {
        return false;
    };
    let (base, suffix) = match rest.split_once('-') {
        Some((base, suffix)) => (base, Some(suffix)),
        None => (rest, None),
    };
    let parts: Vec<&str> = base.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()))
    {
        return false;
    }
    match suffix {
        None => true,
        Some(value) => {
            !value.is_empty()
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
        }
    }
}

pub fn version_from_tag(tag: &str) -> String {
    let version = tag.strip_prefix('v').unwrap_or(tag);
    version.strip_suffix("-mobile").unwrap_or(version).to_string()
}

/// References are sanitized metadata names or opaque locators: no whitespace,
/// control characters, mail addresses or secret-looking query fragments.
pub fn safe_reference(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 512
        && !text
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || ch == '@')
        && !text.contains("token=")
        && !text.contains("password=")
}

pub fn is_conclusion(text: &str) -> bool {
    CONCLUSIONS.contains(&text)
}

pub fn is_state(text: &str) -> bool {
    STATES.contains(&text)
}

pub fn is_channel(text: &str) -> bool {
    CHANNELS.contains(&text)
}

pub fn wildcard_match(pattern: &str, candidate: &str) -> bool {
    let pattern_chars: Vec<char> = pattern.chars().collect();
    let candidate_chars: Vec<char> = candidate.chars().collect();
    let (mut pi, mut ci) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut star_ci = 0usize;
    while ci < candidate_chars.len() {
        if pi < pattern_chars.len()
            && (pattern_chars[pi] == '?' || pattern_chars[pi] == candidate_chars[ci])
        {
            pi += 1;
            ci += 1;
        } else if pi < pattern_chars.len() && pattern_chars[pi] == '*' {
            star = Some(pi);
            star_ci = ci;
            pi += 1;
        } else if let Some(star_index) = star {
            pi = star_index + 1;
            star_ci += 1;
            ci = star_ci;
        } else {
            return false;
        }
    }
    while pi < pattern_chars.len() && pattern_chars[pi] == '*' {
        pi += 1;
    }
    pi == pattern_chars.len()
}
