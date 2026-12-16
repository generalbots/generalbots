//! Port of botskills/integration/skill-creator/scripts/quick_validate.py.

use regex::Regex;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

/// Basic validation of a skill; returns (valid, message) exactly like Python.
pub fn validate_skill(skill_path: &Path) -> (bool, String) {
    let skill_md = skill_path.join("SKILL.md");
    if !skill_md.exists() {
        return (false, "SKILL.md not found".to_string());
    }
    let content = match fs::read_to_string(&skill_md) {
        Ok(value) => value,
        Err(error) => return (false, format!("Unable to read SKILL.md: {error}")),
    };
    if !content.starts_with("---") {
        return (false, "No YAML frontmatter found".to_string());
    }
    let frontmatter_match = match Regex::new(r"(?s)^---\n(.*?)\n---") {
        Ok(pattern) => pattern,
        Err(error) => return (false, format!("Invalid frontmatter format: {error}")),
    };
    let frontmatter = match frontmatter_match.captures(&content) {
        Some(captures) => match captures.get(1) {
            Some(value) => value.as_str(),
            None => return (false, "Invalid frontmatter format".to_string()),
        },
        None => return (false, "Invalid frontmatter format".to_string()),
    };
    if !frontmatter.contains("name:") {
        return (false, "Missing 'name' in frontmatter".to_string());
    }
    if !frontmatter.contains("description:") {
        return (false, "Missing 'description' in frontmatter".to_string());
    }
    let name = Regex::new(r"name:\s*(.+)")
        .ok()
        .and_then(|pattern| pattern.captures(frontmatter))
        .and_then(|captures| {
            captures
                .get(1)
                .map(|value| value.as_str().trim().to_string())
        });
    if let Some(name) = name {
        let valid_chars = Regex::new(r"^[a-z0-9-]+$")
            .map(|pattern| pattern.is_match(&name))
            .unwrap_or(false);
        if !valid_chars {
            return (
                false,
                format!(
                    "Name '{name}' should be hyphen-case (lowercase letters, digits, and hyphens only)"
                ),
            );
        }
        if name.starts_with('-') || name.ends_with('-') || name.contains("--") {
            return (
                false,
                format!(
                    "Name '{name}' cannot start/end with hyphen or contain consecutive hyphens"
                ),
            );
        }
    }
    let description = Regex::new(r"description:\s*(.+)")
        .ok()
        .and_then(|pattern| pattern.captures(frontmatter))
        .and_then(|captures| {
            captures
                .get(1)
                .map(|value| value.as_str().trim().to_string())
        });
    if description
        .as_deref()
        .map(|text| text.contains('<') || text.contains('>'))
        .unwrap_or(false)
    {
        return (
            false,
            "Description cannot contain angle brackets (< or >)".to_string(),
        );
    }
    (true, "Skill is valid!".to_string())
}

pub fn run_cli(args: &[String]) -> ExitCode {
    if args.len() != 1 {
        println!("Usage: python quick_validate.py <skill_directory>");
        return ExitCode::FAILURE;
    }
    let (valid, message) = validate_skill(Path::new(&args[0]));
    println!("{message}");
    if valid {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::temp_dir;

    fn write_skill(root: &Path, content: &str) -> Result<(), String> {
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        fs::write(root.join("SKILL.md"), content).map_err(|e| e.to_string())
    }

    #[test]
    fn validates_good_skill_and_reports_missing_file() -> Result<(), String> {
        let root = temp_dir("quick_validate_good")?;
        let skill = root.join("good-skill");
        write_skill(
            &skill,
            "---\nname: good-skill\ndescription: Does useful things.\n---\n# Good\n",
        )?;
        assert_eq!(validate_skill(&skill), (true, "Skill is valid!".to_string()));
        assert_eq!(
            validate_skill(&root.join("missing")),
            (false, "SKILL.md not found".to_string())
        );
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn reports_frontmatter_and_field_errors() -> Result<(), String> {
        let root = temp_dir("quick_validate_errors")?;
        let cases = [
            ("no-frontmatter", "# hello\n", "No YAML frontmatter found"),
            ("bad-frontmatter", "---\nname: x\n", "Invalid frontmatter format"),
            ("no-name", "---\ndescription: x\n---\n", "Missing 'name' in frontmatter"),
            ("no-desc", "---\nname: x\n---\n", "Missing 'description' in frontmatter"),
            (
                "bad-name",
                "---\nname: Bad_Name\ndescription: x\n---\n",
                "Name 'Bad_Name' should be hyphen-case (lowercase letters, digits, and hyphens only)",
            ),
            (
                "hyphen-name",
                "---\nname: bad--name\ndescription: x\n---\n",
                "Name 'bad--name' cannot start/end with hyphen or contain consecutive hyphens",
            ),
            (
                "angle-desc",
                "---\nname: good\ndescription: has <tag>\n---\n",
                "Description cannot contain angle brackets (< or >)",
            ),
        ];
        for (name, content, expected) in cases {
            let skill = root.join(name);
            write_skill(&skill, content)?;
            let (valid, message) = validate_skill(&skill);
            assert!(!valid, "expected failure for {name}");
            assert_eq!(message, expected, "unexpected message for {name}");
        }
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
