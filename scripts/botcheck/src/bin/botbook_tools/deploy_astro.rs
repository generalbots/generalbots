//! Publish the built Astro BotBook to docs.generalbots.org.

use crate::deploy::{
    contains_ascii_ci, credentials, fetch_url, sftp_put, ssh_exec, tar_create, SITE,
};
use crate::sha256::sha256_hex;
use crate::util::{count_files_recursive, repo_root};
use std::fs;
use std::path::PathBuf;

const ASTRO_LABEL: &str = "deploy_botbook_astro";

pub fn run(args: &[String]) -> i32 {
    let _ = args;
    let (host, user, password) = match credentials() {
        Ok(values) => values,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let root = repo_root();
    let dist = root.join("botbook").join("site").join("dist");
    let tarball = PathBuf::from("/tmp/docs-book-astro.tar.gz");
    let stage = root.join("scripts").join("deploy_botbook_astro_stage.sh");
    let required = [
        "",
        "lite/en/",
        "lite/en/00-start-here/what-gb-lite-is.html",
        "standard/en/",
        "ops/en/",
        "dev/en/",
        "reference/index.html",
        "01-getting-started/overview.html",
        "assets/screen-atlas/en/lite-drive.svg",
    ];
    if !dist.join("index.html").is_file() {
        eprintln!("{ASTRO_LABEL}: no dist/index.html; run npm run build");
        return 1;
    }
    let index = match fs::read(dist.join("index.html")) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{ASTRO_LABEL}: {error}");
            return 1;
        }
    };
    let local_sha = sha256_hex(&index);
    let pages = count_files_recursive(&dist, "html");
    if pages < 1000 {
        eprintln!("{ASTRO_LABEL}: only {pages} pages built");
        return 1;
    }
    if !dist.join("pagefind").join("pagefind.js").is_file() {
        eprintln!("{ASTRO_LABEL}: missing Pagefind index");
        return 1;
    }
    for path in [
        "lite/en/index.html",
        "standard/en/index.html",
        "ops/en/index.html",
        "dev/en/index.html",
        "reference/index.html",
        "01-getting-started/overview.html",
    ] {
        if !dist.join(path).is_file() {
            eprintln!("{ASTRO_LABEL}: missing {path}");
            return 1;
        }
    }
    if let Err(error) = tar_create(&tarball, &dist) {
        eprintln!("{ASTRO_LABEL}: {error}");
        return 1;
    }
    for (local, remote) in [
        (&tarball, "/tmp/docs-book.tar.gz"),
        (&stage, "/tmp/deploy-botbook-astro-stage.sh"),
    ] {
        if let Err(error) = sftp_put(&host, &user, &password, local, remote) {
            eprintln!("{ASTRO_LABEL}: {error}");
            return 1;
        }
    }
    let remote = [
        "chmod +x /tmp/deploy-botbook-astro-stage.sh",
        "sudo incus file push /tmp/docs-book.tar.gz proxy/tmp/docs-book.tar.gz",
        "sudo incus file push /tmp/deploy-botbook-astro-stage.sh proxy/tmp/deploy-botbook-astro-stage.sh",
        "sudo incus exec proxy -- bash /tmp/deploy-botbook-astro-stage.sh",
    ]
    .join(" && ");
    match ssh_exec(&host, &user, &password, &remote) {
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
            eprintln!("{ASTRO_LABEL}: {error}");
            return 1;
        }
    }
    let deployed = match fetch_url(SITE, 8) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("{ASTRO_LABEL}: {error}");
            return 1;
        }
    };
    if sha256_hex(&deployed) != local_sha {
        eprintln!("{ASTRO_LABEL}: deployed index does not match local build");
        return 1;
    }
    for path in required {
        let data = match fetch_url(&format!("{SITE}{path}"), 8) {
            Ok(data) => data,
            Err(error) => {
                eprintln!("{ASTRO_LABEL}: {error}");
                return 1;
            }
        };
        if path.ends_with(".svg") {
            if !contains_ascii_ci(&data, b"<svg") {
                eprintln!("{ASTRO_LABEL}: {path} did not return SVG");
                return 1;
            }
        } else if !contains_ascii_ci(&data, b"<html") {
            eprintln!("{ASTRO_LABEL}: {path} did not return HTML");
            return 1;
        }
    }
    println!(
        "{ASTRO_LABEL}: verified {local_sha} across {} routes",
        required.len()
    );
    0
}
