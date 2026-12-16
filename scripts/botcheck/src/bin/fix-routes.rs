//! Move Astro's file-format landing pages to their published directory routes.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ROUTES: [&str; 10] = [
    "lite",
    "standard",
    "ops",
    "dev",
    "lite/en",
    "standard/en",
    "ops/en",
    "dev/en",
    "books",
    "reference",
];

fn move_landing_pages(dist: &Path) -> io::Result<()> {
    for route in ROUTES {
        let from = format!("{route}.html");
        let to = format!("{route}/index.html");
        let source = dist.join(&from);
        if !source.try_exists()? {
            continue;
        }
        fs::create_dir_all(dist.join(route))?;
        fs::rename(source, dist.join(&to))
            .map_err(|err| io::Error::new(err.kind(), format!("{from} -> {to}: {err}")))?;
        println!("fix-routes: {from} -> {to}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let dist = args.next().map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../botbook/site/dist"),
        PathBuf::from,
    );
    if args.next().is_some() {
        eprintln!("usage: fix-routes [dist-directory]");
        return ExitCode::FAILURE;
    }
    match move_landing_pages(&dist) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("fix-routes: {}: {err}", dist.display());
            ExitCode::FAILURE
        }
    }
}
