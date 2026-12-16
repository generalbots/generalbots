//! Test-only temp directory helper.

use std::env;
use std::fs;
use std::path::PathBuf;

pub fn temp_dir(name: &str) -> Result<PathBuf, String> {
    let directory = env::temp_dir().join(format!(
        "botcheck_integration_tools_{}_{}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    Ok(directory)
}
