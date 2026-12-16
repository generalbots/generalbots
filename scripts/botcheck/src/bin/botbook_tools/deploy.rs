//! Publish built BotBook trees to docs.generalbots.org.

use crate::json::{py_repr_str, J};
use crate::redirects;
use crate::sha256::sha256_hex;
use crate::util::{count_files_recursive, has_child_matching, repo_root};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub(crate) const SITE: &str = "https://docs.generalbots.org/";

pub(crate) fn credential(name: &str) -> Result<String, String> {
    env::var(name).map_err(|_| format!("KeyError: {}", py_repr_str(name)))
}

pub(crate) fn credentials() -> Result<(String, String, String), String> {
    let host = credential("DOCS_DEPLOY_HOST")?;
    let user = env::var("DOCS_DEPLOY_USER").unwrap_or_else(|_| "root".to_owned());
    let password = credential("DOCS_DEPLOY_PASSWORD")?;
    Ok((host, user, password))
}

pub(crate) fn contains_ascii_ci(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle.iter())
            .all(|(left, right)| left.to_ascii_lowercase() == right.to_ascii_lowercase())
    })
}

pub(crate) fn tar_create(tarball: &Path, source: &Path) -> Result<(), String> {
    let status = Command::new("tar")
        .arg("-czf")
        .arg(tarball)
        .arg("-C")
        .arg(source)
        .arg(".")
        .status()
        .map_err(|error| format!("tar failed to start: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("tar failed ({status})"))
    }
}

pub(crate) fn sftp_put(
    host: &str,
    user: &str,
    password: &str,
    local: &Path,
    remote: &str,
) -> Result<(), String> {
    let destination = format!("{user}@{host}:{remote}");
    let output = Command::new("sshpass")
        .arg("-e")
        .arg("scp")
        .arg("-q")
        .arg("-o")
        .arg("StrictHostKeyChecking=no")
        .arg("-o")
        .arg("UserKnownHostsFile=/dev/null")
        .arg("-o")
        .arg("LogLevel=ERROR")
        .arg(local)
        .arg(&destination)
        .env("SSHPASS", password)
        .output()
        .map_err(|error| {
            format!("SSH/SFTP transport unavailable ({error}); sshpass+scp is required")
        })?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("scp failed: {}", stderr.trim()))
    }
}

pub(crate) fn ssh_exec(
    host: &str,
    user: &str,
    password: &str,
    command: &str,
) -> Result<(String, String, i32), String> {
    let target = format!("{user}@{host}");
    let output = Command::new("sshpass")
        .arg("-e")
        .arg("ssh")
        .arg("-o")
        .arg("StrictHostKeyChecking=no")
        .arg("-o")
        .arg("UserKnownHostsFile=/dev/null")
        .arg("-o")
        .arg("LogLevel=ERROR")
        .arg(&target)
        .arg(command)
        .env("SSHPASS", password)
        .output()
        .map_err(|error| {
            format!("SSH/SFTP transport unavailable ({error}); sshpass+ssh is required")
        })?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    let code = output.status.code().unwrap_or(255);
    Ok((stdout, stderr, code))
}

pub(crate) fn fetch_url(url: &str, attempts: usize) -> Result<Vec<u8>, String> {
    let mut last_error = String::new();
    for attempt in 0..attempts {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_secs())
            .unwrap_or(0);
        let target = format!("{url}?verify={stamp}-{attempt}");
        match Command::new("curl")
            .arg("-fsSL")
            .arg("--max-time")
            .arg("30")
            .arg(&target)
            .output()
        {
            Ok(output) if output.status.success() => return Ok(output.stdout),
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                last_error = if stderr.trim().is_empty() {
                    format!("curl exited with {}", output.status)
                } else {
                    stderr.trim().to_owned()
                };
            }
            Err(error) => last_error = error.to_string(),
        }
        thread::sleep(Duration::from_secs(3 * (attempt as u64 + 1)));
    }
    Err(format!("could not fetch {url}: {last_error}"))
}

fn fetch_status_without_following(url: &str) -> Result<(i32, String), String> {
    let output = Command::new("curl")
        .arg("-sS")
        .arg("--max-time")
        .arg("30")
        .arg("-D")
        .arg("-")
        .arg("-o")
        .arg("/dev/null")
        .arg(url)
        .output()
        .map_err(|error| format!("curl failed: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("could not fetch {url}: {}", stderr.trim()));
    }
    let headers = String::from_utf8_lossy(&output.stdout);
    let mut status: Option<i32> = None;
    let mut location = String::new();
    for line in headers.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with("HTTP/") {
            if let Some(code) = line.split_whitespace().nth(1) {
                if let Ok(parsed) = code.parse::<i32>() {
                    status = Some(parsed);
                }
            }
        } else if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("location") {
                location = value.trim().to_owned();
            }
        }
    }
    let status = status.ok_or_else(|| format!("could not fetch {url}: no HTTP status"))?;
    Ok((status, location))
}

fn render_redirects(root: &Path, snippet: &Path) -> Result<(bool, Option<Vec<u8>>), String> {
    let source = root.join("botbook").join("redirects.json");
    if !source.is_file() {
        eprintln!("deploy_botbook: no botbook/redirects.json; publishing without redirects");
        return Ok((true, None));
    }
    let text = match redirects::generate_for_deploy(root) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{error}");
            return Ok((false, None));
        }
    };
    let payload = text.as_bytes().to_vec();
    let has_redir = text
        .lines()
        .any(|line| line.starts_with("redir "));
    if payload.iter().all(|byte| byte.is_ascii_whitespace()) || !has_redir {
        return Ok((true, None));
    }
    fs::write(snippet, &payload).map_err(|error| format!("{}: {error}", snippet.display()))?;
    Ok((true, Some(payload)))
}

fn sample_redirect(root: &Path) -> Result<(String, String), String> {
    let path = root.join("botbook").join("redirects.json");
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let data = J::parse(&text).map_err(|error| error.to_string())?;
    let entries = match &data {
        J::Obj(entries) => entries,
        _ => return Err("redirects.json must be an object".to_owned()),
    };
    let preferred = "/06-channels/storage.html";
    let old = if entries.iter().any(|(key, _)| key.as_str() == preferred) {
        preferred.to_owned()
    } else {
        entries
            .iter()
            .map(|(key, _)| key.clone())
            .min()
            .ok_or_else(|| "redirects.json is empty".to_owned())?
    };
    let expected = entries
        .iter()
        .find(|(key, _)| key.as_str() == old.as_str())
        .and_then(|(_, value)| value.as_str())
        .ok_or_else(|| "redirects.json target is not a string".to_owned())?;
    Ok((old, expected.to_owned()))
}

fn deploy_botbook(args: &[String]) -> i32 {
    let _ = args;
    let (host, user, password) = match credentials() {
        Ok(values) => values,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let root = repo_root();
    let book = root.join("botbook").join("book");
    let tarball = PathBuf::from("/tmp/docs-book.tar.gz");
    let stage = root.join("scripts").join("deploy_botbook_stage.sh");
    let redirect_helper = root.join("scripts").join("botbook_redirect_import.sh");
    let redirect_snippet = PathBuf::from("/tmp/docs-redirects.caddy");

    let index = match fs::read(book.join("index.html")) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    };
    let local_sha = sha256_hex(&index);
    let pages = count_files_recursive(&book, "html");
    if pages < 780 {
        eprintln!("deploy_botbook: only {pages} mdBook pages built");
        return 1;
    }
    if !has_child_matching(&book, "searchindex-", ".js") {
        eprintln!("deploy_botbook: missing mdBook search index");
        return 1;
    }
    let (ok, redirects_payload) = match render_redirects(&root, &redirect_snippet) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    };
    if !ok {
        eprintln!("deploy_botbook: redirect map is invalid; refusing to publish");
        return 1;
    }
    if let Err(error) = tar_create(&tarball, &book) {
        eprintln!("deploy_botbook: {error}");
        return 1;
    }
    let uploads = [
        (tarball.clone(), "/tmp/docs-book.tar.gz".to_owned()),
        (stage, "/tmp/deploy-botbook-stage.sh".to_owned()),
        (
            redirect_helper,
            "/tmp/botbook-redirect-import.sh".to_owned(),
        ),
    ];
    for (local, remote) in &uploads {
        if let Err(error) = sftp_put(&host, &user, &password, local, remote) {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    }
    if redirects_payload.is_some() {
        if let Err(error) = sftp_put(
            &host,
            &user,
            &password,
            &redirect_snippet,
            "/tmp/docs-redirects.caddy",
        ) {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    }
    let mut remote = vec![
        "chmod +x /tmp/deploy-botbook-stage.sh".to_owned(),
        "sudo incus file push /tmp/docs-book.tar.gz proxy/tmp/docs-book.tar.gz".to_owned(),
        "sudo incus file push /tmp/deploy-botbook-stage.sh proxy/tmp/deploy-botbook-stage.sh"
            .to_owned(),
        "sudo incus file push /tmp/botbook-redirect-import.sh proxy/tmp/botbook-redirect-import.sh"
            .to_owned(),
    ];
    if redirects_payload.is_some() {
        remote.push(
            "sudo incus file push /tmp/docs-redirects.caddy proxy/tmp/docs-redirects.caddy"
                .to_owned(),
        );
    }
    remote.push("sudo incus exec proxy -- bash /tmp/deploy-botbook-stage.sh".to_owned());
    match ssh_exec(&host, &user, &password, &remote.join(" && ")) {
        Ok((stdout, stderr, code)) => {
            print!("{stdout}");
            let trimmed = stderr.trim();
            if !trimmed.is_empty() {
                let short: String = trimmed.chars().take(400).collect();
                eprintln!("[remote stderr] {short}");
            }
            if code != 0 {
                return code;
            }
        }
        Err(error) => {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    }

    let deployed = match fetch_url(SITE, 8) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    };
    if sha256_hex(&deployed) != local_sha {
        eprintln!("deploy_botbook: deployed index does not match local build");
        return 1;
    }
    for path in ["books/", "lite/en/", "standard/en/", "ops/en/", "dev/en/"] {
        let data = match fetch_url(&format!("{SITE}{path}"), 8) {
            Ok(data) => data,
            Err(error) => {
                eprintln!("deploy_botbook: {error}");
                return 1;
            }
        };
        if !contains_ascii_ci(&data, b"<html") {
            eprintln!("deploy_botbook: {path} did not return HTML");
            return 1;
        }
    }
    println!("deploy_botbook: verified {local_sha}");
    if redirects_payload.is_none() {
        println!("deploy_botbook: no redirect map shipped; skipped the 301 check");
        return 0;
    }
    let (old, expected) = match sample_redirect(&root) {
        Ok(pair) => pair,
        Err(error) => {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    };
    let url = format!("{}{}", SITE.trim_end_matches('/'), old);
    let (status, location) = match fetch_status_without_following(&url) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("deploy_botbook: {error}");
            return 1;
        }
    };
    if status != 301 || !location.ends_with(&expected) {
        let shown = if location.is_empty() {
            "(none)"
        } else {
            &location
        };
        eprintln!(
            "deploy_botbook: {old} returned {status} -> {shown}, expected 301 -> {expected}"
        );
        return 1;
    }
    println!("deploy_botbook: {old} -> {location} (301)");
    0
}

pub fn run_botbook(args: &[String]) -> i32 {
    deploy_botbook(args)
}

pub fn run_astro(args: &[String]) -> i32 {
    crate::deploy_astro::run(args)
}
