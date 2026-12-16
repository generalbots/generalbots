//! Port of botskills/integration/skill-creator/scripts/package_skill.py.
//!
//! The Python script uses `zipfile.ZIP_DEFLATED`; without a compression crate
//! this port writes a standards-compliant stored (method 0) ZIP archive with
//! the same names, layout and contents.

use crate::paths::resolve_path;
use crate::quick_validate::validate_skill;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn collect_files(directory: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        entries.push((entry.path(), entry.file_type()?));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    for (path, file_type) in entries {
        if file_type.is_dir() {
            collect_files(&path, files)?;
        } else if path.is_file() {
            files.push(path);
        }
    }
    Ok(())
}

fn push_u16(buffer: &mut Vec<u8>, value: u16) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(buffer: &mut Vec<u8>, value: u32) {
    buffer.extend_from_slice(&value.to_le_bytes());
}

struct ZipEntry {
    name: Vec<u8>,
    crc: u32,
    size: u32,
    offset: u32,
}

fn build_stored_zip(skill_path: &Path) -> Result<Vec<u8>, String> {
    let parent = skill_path
        .parent()
        .ok_or_else(|| "skill path has no parent".to_string())?;
    let mut files = Vec::new();
    collect_files(skill_path, &mut files).map_err(|error| error.to_string())?;
    let mut archive = Vec::new();
    let mut entries = Vec::new();
    for file_path in files {
        if archive.len() > u32::MAX as usize {
            return Err("zip archive too large".to_string());
        }
        let relative = file_path
            .strip_prefix(parent)
            .map_err(|error| error.to_string())?;
        let name = relative.to_string_lossy().replace('\\', "/").into_bytes();
        if name.len() > u16::MAX as usize {
            return Err("zip entry name too long".to_string());
        }
        let data = fs::read(&file_path).map_err(|error| error.to_string())?;
        if data.len() > u32::MAX as usize {
            return Err("zip entry too large".to_string());
        }
        let crc = crc32(&data);
        let size = data.len() as u32;
        let offset = archive.len() as u32;
        push_u32(&mut archive, 0x0403_4b50);
        push_u16(&mut archive, 20);
        push_u16(&mut archive, 0x0800);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0x0021);
        push_u32(&mut archive, crc);
        push_u32(&mut archive, size);
        push_u32(&mut archive, size);
        push_u16(&mut archive, name.len() as u16);
        push_u16(&mut archive, 0);
        archive.extend_from_slice(&name);
        archive.extend_from_slice(&data);
        entries.push(ZipEntry { name, crc, size, offset });
    }
    if entries.len() > u16::MAX as usize {
        return Err("too many zip entries".to_string());
    }
    let central_offset = archive.len() as u32;
    for entry in &entries {
        push_u32(&mut archive, 0x0201_4b50);
        push_u16(&mut archive, 20);
        push_u16(&mut archive, 20);
        push_u16(&mut archive, 0x0800);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0x0021);
        push_u32(&mut archive, entry.crc);
        push_u32(&mut archive, entry.size);
        push_u32(&mut archive, entry.size);
        push_u16(&mut archive, entry.name.len() as u16);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0);
        push_u16(&mut archive, 0);
        push_u32(&mut archive, 0);
        push_u32(&mut archive, entry.offset);
        archive.extend_from_slice(&entry.name);
    }
    let central_size = archive.len() as u32 - central_offset;
    push_u32(&mut archive, 0x0605_4b50);
    push_u16(&mut archive, 0);
    push_u16(&mut archive, 0);
    push_u16(&mut archive, entries.len() as u16);
    push_u16(&mut archive, entries.len() as u16);
    push_u32(&mut archive, central_size);
    push_u32(&mut archive, central_offset);
    push_u16(&mut archive, 0);
    Ok(archive)
}

/// Port of `package_skill`: returns zip path, or None after printing error.
pub fn package_skill(skill_path: &Path, output_dir: Option<&Path>) -> Option<PathBuf> {
    let skill_path = match resolve_path(skill_path) {
        Ok(value) => value,
        Err(error) => {
            println!("❌ Error: Skill folder not found: {error}");
            return None;
        }
    };
    if !skill_path.exists() {
        println!("❌ Error: Skill folder not found: {}", skill_path.display());
        return None;
    }
    if !skill_path.is_dir() {
        println!("❌ Error: Path is not a directory: {}", skill_path.display());
        return None;
    }
    let skill_md = skill_path.join("SKILL.md");
    if !skill_md.exists() {
        println!("❌ Error: SKILL.md not found in {}", skill_path.display());
        return None;
    }
    println!("🔍 Validating skill...");
    let (valid, message) = validate_skill(&skill_path);
    if !valid {
        println!("❌ Validation failed: {message}");
        println!("   Please fix the validation errors before packaging.");
        return None;
    }
    println!("✅ {message}\n");
    let skill_name = match skill_path.file_name() {
        Some(name) => name.to_string_lossy().to_string(),
        None => {
            println!("❌ Error: Skill folder has no name: {}", skill_path.display());
            return None;
        }
    };
    let explicit_output = output_dir.filter(|path| !path.as_os_str().is_empty());
    let output_path = match explicit_output {
        Some(path) => match resolve_path(path) {
            Ok(resolved) => resolved,
            Err(error) => {
                println!("❌ Error creating zip file: {error}");
                return None;
            }
        },
        None => match std::env::current_dir() {
            Ok(path) => path,
            Err(error) => {
                println!("❌ Error creating zip file: {error}");
                return None;
            }
        },
    };
    if explicit_output.is_some() {
        match fs::create_dir_all(&output_path) {
            Ok(()) => {}
            Err(error) => {
                println!("❌ Error creating zip file: {error}");
                return None;
            }
        }
    }
    let zip_filename = output_path.join(format!("{skill_name}.zip"));
    let parent = match skill_path.parent() {
        Some(path) => path,
        None => {
            println!("❌ Error creating zip file: skill path has no parent");
            return None;
        }
    };
    let mut files = Vec::new();
    if let Err(error) = collect_files(&skill_path, &mut files) {
        println!("❌ Error creating zip file: {error}");
        return None;
    }
    for file_path in &files {
        let relative = match file_path.strip_prefix(parent) {
            Ok(value) => value,
            Err(error) => {
                println!("❌ Error creating zip file: {error}");
                return None;
            }
        };
        println!("  Added: {}", relative.to_string_lossy().replace('\\', "/"));
    }
    let archive = match build_stored_zip(&skill_path) {
        Ok(value) => value,
        Err(error) => {
            println!("❌ Error creating zip file: {error}");
            return None;
        }
    };
    if let Err(error) = fs::write(&zip_filename, archive) {
        println!("❌ Error creating zip file: {error}");
        return None;
    }
    println!("\n✅ Successfully packaged skill to: {}", zip_filename.display());
    Some(zip_filename)
}

fn print_usage() {
    println!("Usage: python utils/package_skill.py <path/to/skill-folder> [output-directory]");
    println!("\nExample:");
    println!("  python utils/package_skill.py skills/public/my-skill");
    println!("  python utils/package_skill.py skills/public/my-skill ./dist");
}

pub fn run_cli(args: &[String]) -> ExitCode {
    if args.is_empty() {
        print_usage();
        return ExitCode::FAILURE;
    }
    let skill_path = Path::new(&args[0]);
    let output_dir = args.get(1).map(Path::new);
    println!("📦 Packaging skill: {}", skill_path.display());
    if let Some(output) = output_dir.filter(|path| !path.as_os_str().is_empty()) {
        println!("   Output directory: {}", output.display());
    }
    println!();
    match package_skill(skill_path, output_dir) {
        Some(_) => ExitCode::SUCCESS,
        None => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_dir;

    fn create_skill(root: &Path, name: &str, valid: bool) -> Result<PathBuf, String> {
        let skill = root.join(name);
        fs::create_dir_all(skill.join("scripts")).map_err(|e| e.to_string())?;
        let content = if valid {
            "---\nname: packaged-skill\ndescription: Useful skill.\n---\n# Packaged\n"
        } else {
            "# Missing frontmatter\n"
        };
        fs::write(skill.join("SKILL.md"), content).map_err(|e| e.to_string())?;
        fs::write(skill.join("scripts/example.py"), "print('hi')\n").map_err(|e| e.to_string())?;
        Ok(skill)
    }

    #[test]
    fn packages_skill_into_zip_with_folder_prefix() -> Result<(), String> {
        let root = temp_dir("package_skill")?;
        let skill = create_skill(&root, "packaged-skill", true)?;
        let output = root.join("dist");
        let zip = match package_skill(&skill, Some(&output)) {
            Some(path) => path,
            None => return Err("package_skill returned None".to_string()),
        };
        let bytes = fs::read(&zip).map_err(|e| e.to_string())?;
        assert_eq!(
            zip.file_name().and_then(|name| name.to_str()),
            Some("packaged-skill.zip")
        );
        assert!(bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]));
        assert!(bytes
            .windows(4)
            .any(|window| window == &[0x50, 0x4b, 0x05, 0x06][..]));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("packaged-skill/SKILL.md"));
        assert!(text.contains("packaged-skill/scripts/example.py"));
        assert!(text.contains("print('hi')"));
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn refuses_invalid_or_missing_skill() -> Result<(), String> {
        let root = temp_dir("package_skill_errors")?;
        let invalid = create_skill(&root, "invalid-skill", false)?;
        assert!(package_skill(&invalid, Some(&root.join("dist"))).is_none());
        assert!(!root.join("dist/invalid-skill.zip").exists());
        assert!(package_skill(&root.join("missing"), None).is_none());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
