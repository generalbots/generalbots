use super::data::RenderedPage;
use super::{Result, LOCALE};
use serde::de::DeserializeOwned;
use std::collections::BTreeSet;
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

pub(super) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let json = fs::read(path).map_err(|err| format!("{}: {err}", path.display()))?;
    serde_json::from_slice(&json).map_err(|err| format!("{}: {err}", path.display()).into())
}

fn ensure_directory(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(format!("{}: expected a real directory", path.display()).into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(path).map_err(|err| format!("{}: {err}", path.display()).into())
        }
        Err(err) => Err(format!("{}: {err}", path.display()).into()),
    }
}

fn output_directory(site: &Path, parts: &[&str]) -> Result<PathBuf> {
    ensure_directory(site)?;
    let mut path = site.to_path_buf();
    for part in parts {
        path.push(part);
        ensure_directory(&path)?;
    }
    Ok(path)
}

fn replace_file(
    path: &Path,
    write_contents: impl FnOnce(&mut File) -> io::Result<()>,
) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(format!("{}: expected a regular file", path.display()).into());
        }
        Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err.into()),
        _ => {}
    }
    let parent = path.parent().ok_or("output file has no parent directory")?;
    let (mut file, temporary) = loop {
        let name = format!(
            ".prepare-content-{}-{}.tmp",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        );
        let temporary = parent.join(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => break (file, temporary),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("{}: {err}", path.display()).into()),
        }
    };
    let result = write_contents(&mut file);
    drop(file);
    let result = result.and_then(|()| fs::rename(&temporary, path));
    if let Err(err) = result {
        let _ = fs::remove_file(temporary);
        return Err(format!("{}: {err}", path.display()).into());
    }
    Ok(())
}

pub(super) fn write_nav(site: &Path, nav: &str) -> Result<()> {
    let directory = output_directory(site, &["src", "data"])?;
    replace_file(&directory.join("nav.json"), |file| {
        io::Write::write_all(file, nav.as_bytes())
    })
}

pub(super) fn write_pages(site: &Path, book: &str, pages: &[RenderedPage]) -> Result<()> {
    let directory = output_directory(site, &["src", "content", book, LOCALE])?;
    let mut retained = BTreeSet::new();
    for page in pages {
        let name = Path::new(&page.filename);
        if name.file_name() != Some(name.as_os_str()) {
            return Err(format!("{}: invalid generated filename", page.filename).into());
        }
        replace_file(&directory.join(name), |file| {
            io::Write::write_all(file, page.markdown.as_bytes())
        })?;
        retained.insert(name.as_os_str());
    }
    for entry in fs::read_dir(&directory)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().ends_with(".md") && !retained.contains(name.as_os_str()) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

pub(super) fn sync_assets(source: &Path, site: &Path) -> Result<()> {
    match fs::symlink_metadata(source) {
        Ok(metadata) if metadata.is_dir() => {}
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(format!("{}: assets root is a symlink", source.display()).into());
        }
        Ok(_) => return Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    }
    let source = source.canonicalize()?;
    let target = output_directory(site, &["public", "assets"])?;
    copy_assets(&source, &source, &target, &mut BTreeSet::new())
}

fn copy_assets(
    root: &Path,
    source: &Path,
    target: &Path,
    ancestors: &mut BTreeSet<PathBuf>,
) -> Result<()> {
    if !ancestors.insert(source.to_path_buf()) {
        return Err(format!("{}: recursive asset symlink", source.display()).into());
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let original = entry.path();
        let path = original.canonicalize()?;
        if !path.starts_with(root) {
            return Err(format!(
                "{}: asset symlink resolves outside the asset tree",
                original.display()
            )
            .into());
        }
        let destination = target.join(entry.file_name());
        let metadata = fs::metadata(&path)?;
        if metadata.is_dir() {
            ensure_directory(&destination)?;
            copy_assets(root, &path, &destination, ancestors)?;
        } else if metadata.is_file() {
            replace_file(&destination, |file| {
                io::copy(&mut File::open(&path)?, file)?;
                file.set_permissions(metadata.permissions())?;
                let mut times = FileTimes::new();
                if let Ok(time) = metadata.accessed() {
                    times = times.set_accessed(time);
                }
                if let Ok(time) = metadata.modified() {
                    times = times.set_modified(time);
                }
                file.set_times(times)
            })?;
        } else {
            return Err(format!("{}: unsupported asset file type", path.display()).into());
        }
    }
    ancestors.remove(source);
    Ok(())
}
