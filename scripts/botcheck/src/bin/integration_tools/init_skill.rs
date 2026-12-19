//! Port of botskills/integration/skill-creator/scripts/init_skill.py.

use crate::paths::resolve_path;
use crate::templates::{EXAMPLE_ASSET, EXAMPLE_REFERENCE, EXAMPLE_SCRIPT, SKILL_TEMPLATE};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// Port of `title_case_skill_name`: hyphenated name -> Title Case.
pub fn title_case_skill_name(skill_name: &str) -> String {
    skill_name
        .split('-')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => {
                    let mut capitalized: String = first.to_uppercase().collect();
                    capitalized.push_str(&chars.as_str().to_lowercase());
                    capitalized
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(unix)]
fn set_executable(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions)
}

#[cfg(not(unix))]
fn set_executable(path: &Path) -> std::io::Result<()> {
    let _ = path;
    Ok(())
}

/// Port of `init_skill`: returns created path, or None after printing error.
pub fn init_skill(skill_name: &str, path: &Path) -> Option<PathBuf> {
    let base = match resolve_path(path) {
        Ok(value) => value,
        Err(error) => {
            println!("❌ Error creating directory: {error}");
            return None;
        }
    };
    let skill_dir = base.join(skill_name);
    if skill_dir.exists() {
        println!("❌ Error: Skill directory already exists: {}", skill_dir.display());
        return None;
    }
    if let Err(error) = fs::create_dir_all(&skill_dir) {
        println!("❌ Error creating directory: {error}");
        return None;
    }
    println!("✅ Created skill directory: {}", skill_dir.display());
    let skill_title = title_case_skill_name(skill_name);
    let skill_content = SKILL_TEMPLATE
        .replace("{skill_name}", skill_name)
        .replace("{skill_title}", &skill_title);
    let skill_md_path = skill_dir.join("SKILL.md");
    if let Err(error) = fs::write(&skill_md_path, skill_content) {
        println!("❌ Error creating SKILL.md: {error}");
        return None;
    }
    println!("✅ Created SKILL.md");
    let resource_result = (|| -> std::io::Result<()> {
        let scripts_dir = skill_dir.join("scripts");
        fs::create_dir_all(&scripts_dir)?;
        let example_script = scripts_dir.join("example.py");
        fs::write(
            &example_script,
            EXAMPLE_SCRIPT.replace("{skill_name}", skill_name),
        )?;
        set_executable(&example_script)?;
        println!("✅ Created scripts/example.py");
        let references_dir = skill_dir.join("references");
        fs::create_dir_all(&references_dir)?;
        let example_reference = references_dir.join("api_reference.md");
        fs::write(
            &example_reference,
            EXAMPLE_REFERENCE.replace("{skill_title}", &skill_title),
        )?;
        println!("✅ Created references/api_reference.md");
        let assets_dir = skill_dir.join("assets");
        fs::create_dir_all(&assets_dir)?;
        let example_asset = assets_dir.join("example_asset.txt");
        fs::write(&example_asset, EXAMPLE_ASSET)?;
        println!("✅ Created assets/example_asset.txt");
        Ok(())
    })();
    if let Err(error) = resource_result {
        println!("❌ Error creating resource directories: {error}");
        return None;
    }
    println!(
        "\n✅ Skill '{skill_name}' initialized successfully at {}",
        skill_dir.display()
    );
    println!("\nNext steps:");
    println!("1. Edit SKILL.md to complete the TODO items and update the description");
    println!("2. Customize or delete the example files in scripts/, references/, and assets/");
    println!("3. Run the validator when ready to check the skill structure");
    Some(skill_dir)
}

fn print_usage() {
    println!("Usage: init_skill.py <skill-name> --path <path>");
    println!("\nSkill name requirements:");
    println!("  - Hyphen-case identifier (e.g., 'data-analyzer')");
    println!("  - Lowercase letters, digits, and hyphens only");
    println!("  - Max 40 characters");
    println!("  - Must match directory name exactly");
    println!("\nExamples:");
    println!("  init_skill.py my-new-skill --path skills/public");
    println!("  init_skill.py my-api-helper --path skills/private");
    println!("  init_skill.py custom-skill --path /custom/location");
}

pub fn run_cli(args: &[String]) -> ExitCode {
    if args.len() < 3 || args.get(1).map(String::as_str) != Some("--path") {
        print_usage();
        return ExitCode::FAILURE;
    }
    let skill_name = match args.first() {
        Some(value) => value.as_str(),
        None => {
            print_usage();
            return ExitCode::FAILURE;
        }
    };
    let path = match args.get(2) {
        Some(value) => Path::new(value),
        None => {
            print_usage();
            return ExitCode::FAILURE;
        }
    };
    println!("🚀 Initializing skill: {skill_name}");
    println!("   Location: {}", path.display());
    println!();
    match init_skill(skill_name, path) {
        Some(_) => ExitCode::SUCCESS,
        None => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_dir;

    #[test]
    fn title_case_matches_python_capitalize() {
        assert_eq!(title_case_skill_name("my-new-skill"), "My New Skill");
        assert_eq!(title_case_skill_name("my-API-helper"), "My Api Helper");
        assert_eq!(title_case_skill_name("single"), "Single");
        assert_eq!(title_case_skill_name("a--b"), "A  B");
    }

    #[test]
    fn init_skill_creates_templates_and_rejects_duplicate() -> Result<(), String> {
        let root = temp_dir("init_skill")?;
        let created = match init_skill("my-new-skill", &root) {
            Some(path) => path,
            None => return Err("init_skill returned None".to_string()),
        };
        let skill_md = fs::read_to_string(created.join("SKILL.md")).map_err(|e| e.to_string())?;
        assert!(skill_md.starts_with("---\nname: my-new-skill\n"));
        assert!(skill_md.contains("# My New Skill"));
        assert!(skill_md.contains("description: [TODO:"));
        let script = fs::read_to_string(created.join("scripts/example.py"))
            .map_err(|e| e.to_string())?;
        assert!(script.contains("Example helper script for my-new-skill"));
        assert!(script.starts_with("#!/usr/bin/env python3\n"));
        let reference = fs::read_to_string(created.join("references/api_reference.md"))
            .map_err(|e| e.to_string())?;
        assert!(reference.starts_with("# Reference Documentation for My New Skill\n"));
        let asset = fs::read_to_string(created.join("assets/example_asset.txt"))
            .map_err(|e| e.to_string())?;
        assert!(asset.ends_with("Actual assets can be any file type.\n"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(created.join("scripts/example.py"))
                .map_err(|e| e.to_string())?
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o755);
        }
        let duplicate = init_skill("my-new-skill", &root);
        assert!(duplicate.is_none());
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
