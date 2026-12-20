//! Default prompt/skills support for the sample tenant (#4538).
//!
//! A fresh bot should start with a small, curated set of Agent Skills instead
//! of requiring a `.docx`/`.md` drop in Drive. The packages are the same
//! `botskills/**/SKILL.md` documents the runtime imports through
//! `POST /api/sources/skills`, parsed with the same front-matter/hash contract
//! so re-importing a package is idempotent and the hash matches.

use super::*;
use sha2::{Digest, Sha256};

/// Curated starter set: enough for office documents and marketing copy without
/// advertising all 100+ bundled packages in every system prompt. Each enabled
/// skill costs one `name: description` line in the prompt.
const BUNDLED_SKILLS: &[&str] = &[
    include_str!("../../../../../botskills/office/docx/SKILL.md"),
    include_str!("../../../../../botskills/office/xlsx/SKILL.md"),
    include_str!("../../../../../botskills/office/pdf/SKILL.md"),
    include_str!("../../../../../botskills/content/seo-on-page/SKILL.md"),
    include_str!("../../../../../botskills/content/ad-copy/SKILL.md"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BundledSkill {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub instructions: String,
    pub hash: String,
}

/// Parses the small YAML front-matter subset used by the bundled skills:
/// `name`, `description` (inline or `|`/`>` block), `version`, then the body.
/// Mirrors `botsources::handlers::sources_handlers::skills_package` so the
/// stored hash and body match `POST /api/sources/skills`.
pub(super) fn parse_bundled_skill(markdown: &str) -> Result<BundledSkill, String> {
    let normalized = markdown.replace("\r\n", "\n");
    let mut lines = normalized.lines();
    if lines.next().unwrap_or("").trim() != "---" {
        return Err("bundled SKILL.md must start with ---".to_string());
    }

    let mut name = String::new();
    let mut description = String::new();
    let mut version = String::new();
    let mut body = String::new();
    let mut closed = false;
    let mut block_key: Option<&str> = None;
    let mut block_lines: Vec<String> = Vec::new();

    fn flush(
        key: &mut Option<&str>,
        lines: &mut Vec<String>,
        name: &mut String,
        description: &mut String,
        version: &mut String,
    ) {
        let Some(key) = key.take() else { return };
        let value = lines.drain(..).collect::<Vec<_>>().join(" ");
        let value = value.trim().to_string();
        if value.is_empty() {
            return;
        }
        match key {
            "name" => *name = value,
            "description" => *description = value,
            "version" => *version = value,
            _ => {}
        }
    }

    for line in lines {
        if closed {
            body.push_str(line);
            body.push('\n');
            continue;
        }
        if line.trim() == "---" {
            flush(&mut block_key, &mut block_lines, &mut name, &mut description, &mut version);
            closed = true;
            continue;
        }
        if block_key.is_some() {
            if line.starts_with(' ') || line.starts_with('\t') || line.trim().is_empty() {
                block_lines.push(line.trim().to_string());
                continue;
            }
            flush(&mut block_key, &mut block_lines, &mut name, &mut description, &mut version);
        }
        if let Some((key, raw)) = line.split_once(':') {
            let key = key.trim();
            let value = raw.trim().trim_matches('"').trim_matches('\'');
            if matches!(value, "|" | ">" | "|-" | ">-") {
                block_key = Some(match key {
                    "name" => "name",
                    "description" => "description",
                    "version" => "version",
                    _ => "",
                });
                block_lines.clear();
                continue;
            }
            match key {
                "name" => name = value.to_string(),
                "description" => description = value.to_string(),
                "version" => version = value.to_string(),
                _ => {}
            }
        }
    }
    flush(&mut block_key, &mut block_lines, &mut name, &mut description, &mut version);

    if !closed {
        return Err("bundled SKILL.md front-matter is not closed".to_string());
    }
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("bundled SKILL.md has no name".to_string());
    }
    let id = name.to_lowercase().replace(' ', "-");
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!("bundled skill has invalid slug {id:?}"));
    }
    let instructions = body.trim().to_string();
    if instructions.is_empty() {
        return Err(format!("bundled skill {id} has empty instructions"));
    }
    let description = if description.trim().is_empty() {
        format!("Imported skill {id}")
    } else {
        description.trim().to_string()
    };
    let version = if version.trim().is_empty() {
        "unversioned".to_string()
    } else {
        version.trim().to_string()
    };
    let mut hasher = Sha256::new();
    hasher.update(normalized.as_bytes());
    let hash = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();

    Ok(BundledSkill {
        id,
        name,
        description,
        version,
        instructions,
        hash,
    })
}

/// Seeds the curated starter skills for the sample bot. Idempotent: existing
/// rows (including a user-edited package with the same id) are left untouched.
pub(super) fn seed_default_skills(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
) -> Result<(), String> {
    for raw in BUNDLED_SKILLS {
        let skill = parse_bundled_skill(raw)?;
        sql_query(
            "INSERT INTO bot_skills \
             (id, bot_id, skill_id, name, description, installed_by, installed_at, \
              content, content_hash, version, enabled) \
             VALUES ($1, $2, $3, $4, $5, $6, NOW(), $7, $8, $9, TRUE) \
             ON CONFLICT (bot_id, skill_id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(Uuid::new_v4())
        .bind::<SqlUuid, _>(s.bot_id)
        .bind::<Text, _>(&skill.id)
        .bind::<Text, _>(&skill.name)
        .bind::<Text, _>(&skill.description)
        .bind::<SqlUuid, _>(s.user_id)
        .bind::<Text, _>(&skill.instructions)
        .bind::<Text, _>(&skill.hash)
        .bind::<Text, _>(&skill.version)
        .execute(conn)
        .map_err(|e| format!("seed skill {}: {e}", skill.id))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_bundled_starter_skill_parses_with_a_stable_hash() {
        let mut ids = std::collections::BTreeSet::new();
        for raw in BUNDLED_SKILLS {
            let skill = parse_bundled_skill(raw).expect("bundled starter skill parses");
            assert!(!skill.name.is_empty());
            assert!(!skill.description.is_empty());
            assert!(!skill.description.contains(" | "));
            assert!(!skill.instructions.is_empty());
            assert_eq!(skill.hash.len(), 64, "sha256 hex for {}", skill.id);
            assert!(ids.insert(skill.id.clone()), "duplicate starter skill {}", skill.id);
        }
        assert_eq!(ids.len(), BUNDLED_SKILLS.len());
    }

    #[test]
    fn starter_set_is_small_enough_for_every_prompt() {
        assert!(BUNDLED_SKILLS.len() <= 8);
    }
}
