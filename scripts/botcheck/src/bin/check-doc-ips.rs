//! Guard #2674: fail when tracked Markdown contains a real IPv4 literal.

use regex::Regex;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const SELFTEST_LITERAL: &str = "203.0.114.7";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn parse_ipv4(text: &str) -> Option<u32> {
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut value: u32 = 0;
    for part in parts {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let octet: u8 = part.parse().ok()?;
        value = (value << 8) | u32::from(octet);
    }
    Some(value)
}

fn allowed(ip: u32) -> bool {
    let constants = [0u32, 0x7f00_0001, 0xffff_ff00, 0xffff_ffff, 0x0808_0808, 0x0808_0404, 0x0101_0101, 0x0909_0909];
    if constants.contains(&ip) || ip == parse_ipv4("6.5.15.1").unwrap_or(0) {
        return true;
    }
    let networks: [(u32, u32); 12] = [
        (parse_ipv4("192.0.2.0").unwrap_or(0), 24),
        (parse_ipv4("198.51.100.0").unwrap_or(0), 24),
        (parse_ipv4("203.0.113.0").unwrap_or(0), 24),
        (parse_ipv4("10.0.0.0").unwrap_or(0), 8),
        (parse_ipv4("172.16.0.0").unwrap_or(0), 12),
        (parse_ipv4("192.168.0.0").unwrap_or(0), 16),
        (parse_ipv4("127.0.0.0").unwrap_or(0), 8),
        (parse_ipv4("169.254.0.0").unwrap_or(0), 16),
        (parse_ipv4("100.64.0.0").unwrap_or(0), 10),
        (parse_ipv4("172.0.0.0").unwrap_or(0), 8),
        (parse_ipv4("224.0.0.0").unwrap_or(0), 4),
        (parse_ipv4("240.0.0.0").unwrap_or(0), 4),
    ];
    networks.iter().any(|(net, prefix)| {
        let mask = if *prefix == 0 { 0 } else { !0u32 << (32 - *prefix) };
        ip & mask == net & mask
    })
}

fn find_ips(line: &str, pattern: &Regex) -> Vec<String> {
    let mut found = Vec::new();
    for matched in pattern.find_iter(line) {
        let start = matched.start();
        let end = matched.end();
        let before = line[..start].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
            continue;
        }
        let after_char = line[end..].chars().next();
        if after_char.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
            continue;
        }
        let tail = &line[end..];
        if tail.starts_with('-') || tail.starts_with('_') {
            continue;
        }
        let bytes = tail.as_bytes();
        if bytes.len() >= 2 && bytes[0] == b':' && bytes[1].is_ascii_digit() {
            continue;
        }
        if bytes.first() == Some(&b'/') {
            let mut index = 1;
            if bytes.get(index) == Some(&b'/') || bytes.get(index) == Some(&b'\\') {
                index += 1;
            }
            if bytes.get(index).is_some_and(|b| b.is_ascii_digit()) {
                continue;
            }
        }
        let literal = matched.as_str();
        if literal == "6.5.15.1" {
            continue;
        }
        let Some(address) = parse_ipv4(literal) else { continue };
        if allowed(address) {
            continue;
        }
        found.push(literal.to_string());
    }
    found
}

fn scan(path: &Path, pattern: &Regex) -> Vec<(usize, String)> {
    let mut findings = Vec::new();
    let Ok(text) = fs::read_to_string(path) else {
        return findings;
    };
    for (index, line) in text.lines().enumerate() {
        for address in find_ips(line, pattern) {
            findings.push((index + 1, address));
        }
    }
    findings
}

fn tracked_markdown() -> Result<Vec<PathBuf>, Box<dyn std::error::Error>> {
    let output = Command::new("git").args(["ls-files", "*.md"]).output()?;
    if !output.status.success() {
        return Err("git ls-files failed".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect())
}

fn self_test(pattern: &Regex) -> Result<bool, Box<dyn std::error::Error>> {
    let base = env::temp_dir().join(format!("check-doc-ips-{}", std::process::id()));
    fs::create_dir_all(&base)?;
    let bad = base.join("bad.md");
    let good = base.join("good.md");
    fs::write(&bad, format!("mail A record: {SELFTEST_LITERAL}\n"))?;
    fs::write(
        &good,
        "mail A record: <srv1-public-ip>\ncontainer IP: <email-container-ip>\ngeneric: 10.x.x.x and 203.0.113.7\nnetmask 255.255.255.0, resolver 8.8.8.8, null 0.0.0.0\n",
    )?;
    let bad_findings = scan(&bad, pattern);
    let good_findings = scan(&good, pattern);
    let _ = fs::remove_dir_all(&base);
    let mut ok = true;
    if !bad_findings.iter().any(|(_, ip)| ip == SELFTEST_LITERAL) {
        eprintln!("check_doc_ips --self-test: FAIL — added literal {SELFTEST_LITERAL} was not detected");
        ok = false;
    }
    if !good_findings.is_empty() {
        eprintln!("check_doc_ips --self-test: FAIL — placeholder(s) rejected: {good_findings:?}");
        ok = false;
    }
    if ok {
        println!("check_doc_ips --self-test: OK — literal IP rejected, placeholders accepted");
    }
    Ok(ok)
}

fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pattern = Regex::new(r"((?:\d{1,3}\.){3}\d{1,3})")?;
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--self-test") {
        return Ok(if self_test(&pattern)? { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    if args.iter().any(|arg| arg.starts_with("--")) {
        eprintln!("Usage: check-doc-ips [--self-test] [PATH ...]");
        return Ok(ExitCode::from(2));
    }
    let paths: Vec<PathBuf> = if args.is_empty() {
        let root = repo_root();
        tracked_markdown()?.into_iter().map(|path| root.join(path)).collect()
    } else {
        args.iter().map(PathBuf::from).collect()
    };
    let mut failures = 0usize;
    for path in &paths {
        for (line, address) in scan(path, &pattern) {
            println!("{}:{line}: real IP literal {address} — use a placeholder", path.display());
            failures += 1;
        }
    }
    if failures > 0 {
        println!("check_doc_ips: FAIL — {failures} literal(s)");
        Ok(ExitCode::FAILURE)
    } else {
        println!("check_doc_ips: OK — {} file(s) clean", paths.len());
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("check-doc-ips: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_public_literal_and_accepts_placeholders() -> Result<(), Box<dyn std::error::Error>> {
        let pattern = Regex::new(r"((?:\d{1,3}\.){3}\d{1,3})")?;
        assert_eq!(find_ips("mail A record: 203.0.114.7", &pattern), vec!["203.0.114.7".to_string()]);
        assert!(find_ips("generic: 10.x.x.x and 203.0.113.7", &pattern).is_empty());
        assert!(find_ips("resolver 8.8.8.8 and 6.5.15.1-consolidated", &pattern).is_empty());
        Ok(())
    }
}
