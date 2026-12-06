//! The goals contract the pack must satisfy before the seed writes a row
//! (#3229): level → unit, alignment, key-result bounds and template bounds.

use super::*;

/// Validate one key result against the bounds `validate_key_result` enforces.
pub(crate) fn validate_key_result(key_result: &PackKeyResult, field: &str) -> Result<(), String> {
    let title = key_result.title.trim();
    if title.is_empty() {
        return Err(format!("{field}.title: required"));
    }
    if title.len() > MAX_TITLE {
        return Err(format!("{field}.title: too_long"));
    }
    if key_result.description.len() > MAX_DESCRIPTION {
        return Err(format!("{field}.description: too_long"));
    }
    if !matches!(
        key_result.metric_type.as_str(),
        "percentage" | "number" | "currency" | "boolean"
    ) {
        return Err(format!("{field}.metric_type: unknown"));
    }
    if !matches!(
        key_result.scoring_type.as_str(),
        "linear" | "percentage" | "inverse" | "binary"
    ) {
        return Err(format!("{field}.scoring_type: unknown"));
    }
    for (name, value) in [
        ("start_value", key_result.start_value),
        ("target_value", key_result.target_value),
        ("current_value", key_result.current_value),
        ("weight", key_result.weight),
    ] {
        if !value.is_finite() {
            return Err(format!("{field}.{name}: not_finite"));
        }
    }
    if key_result.weight <= 0.0 {
        return Err(format!("{field}.weight: not_positive"));
    }
    if key_result.scoring_type == "inverse" && key_result.start_value <= key_result.target_value {
        return Err(format!(
            "{field}.start_value: inverse_needs_start_above_target"
        ));
    }
    if key_result.scoring_type == "linear"
        && (key_result.target_value - key_result.start_value).abs() < 1e-9
    {
        return Err(format!("{field}.target_value: linear_needs_span"));
    }
    let unit = key_result.unit.trim();
    if unit.is_empty() || unit.len() > MAX_UNIT {
        return Err(format!("{field}.unit: invalid"));
    }
    if !key_result.description.contains(key_result.cadence.human()) {
        return Err(format!("{field}.description: cadence_missing"));
    }
    Ok(())
}

fn validate_tags(tags: &[String], field: &str) -> Result<(), String> {
    if tags.len() > MAX_TAGS {
        return Err(format!("{field}: too_many"));
    }
    for tag in tags {
        if tag.trim().is_empty() || tag.len() > MAX_TAG {
            return Err(format!("{field}: invalid_tag"));
        }
    }
    Ok(())
}

fn validate_slug(slug: &str) -> Result<(), String> {
    let length = slug.chars().count();
    let valid = (2..=80).contains(&length)
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
        && slug.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        });
    if valid {
        Ok(())
    } else {
        Err(format!("unit {slug}: slug_invalid"))
    }
}

fn all_units(pack: &GoalPack) -> Vec<&PackUnit> {
    let mut units = vec![&pack.company];
    units.extend(pack.departments.iter());
    units.extend(pack.teams.iter());
    units
}

fn find_unit<'a>(pack: &'a GoalPack, slug: &str) -> Option<&'a PackUnit> {
    all_units(pack).into_iter().find(|unit| unit.slug == slug)
}

fn validate_units(pack: &GoalPack) -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    for unit in all_units(pack) {
        validate_slug(&unit.slug)?;
        if seen.contains(&unit.slug.as_str()) {
            return Err(format!("unit {}: duplicate", unit.slug));
        }
        seen.push(&unit.slug);
        if unit.name.trim().is_empty() || unit.name.chars().count() > MAX_NAME {
            return Err(format!("unit {}: name_invalid", unit.slug));
        }
    }
    if pack.company.kind != "company" || pack.company.parent.is_some() {
        return Err("company: company_root_required".to_string());
    }
    for department in &pack.departments {
        if department.kind != "department" {
            return Err(format!(
                "unit {}: kind_required_department",
                department.slug
            ));
        }
        if department.parent.as_deref() != Some(pack.company.slug.as_str()) {
            return Err(format!("unit {}: parent_must_be_company", department.slug));
        }
    }
    for team in &pack.teams {
        if team.kind != "team" {
            return Err(format!("unit {}: kind_required_team", team.slug));
        }
        let Some(parent) = team.parent.as_deref() else {
            return Err(format!("unit {}: parent_required", team.slug));
        };
        let is_department = pack
            .departments
            .iter()
            .any(|department| department.slug == parent);
        if !is_department {
            return Err(format!("unit {}: parent_must_be_department", team.slug));
        }
    }
    Ok(())
}

fn check_level_units(objective: &PackObjective, field: &str) -> Result<(), String> {
    match objective.level.as_str() {
        "company" => {
            if objective.department.is_some() || objective.team.is_some() {
                return Err(format!("{field}: unit_not_allowed"));
            }
            Ok(())
        }
        "department" => {
            if objective.department.is_none() {
                return Err(format!("{field}: unit_required"));
            }
            if objective.team.is_some() {
                return Err(format!("{field}: unit_not_allowed"));
            }
            Ok(())
        }
        "team" => {
            if objective.department.is_none() || objective.team.is_none() {
                return Err(format!("{field}: unit_required"));
            }
            Ok(())
        }
        "individual" => Ok(()),
        _ => Err(format!("{field}: unknown_level")),
    }
}

fn check_alignment(
    parent: &PackObjective,
    child: &PackObjective,
    field: &str,
) -> Result<(), String> {
    match parent.level.as_str() {
        "company" => Ok(()),
        "department" => {
            if child.level == "company" {
                return Err(format!("{field}: cross_level"));
            }
            if parent.department.is_some() && parent.department == child.department {
                Ok(())
            } else {
                Err(format!("{field}: cross_department"))
            }
        }
        "team" => {
            if matches!(child.level.as_str(), "company" | "department") {
                return Err(format!("{field}: cross_level"));
            }
            if parent.team.is_some() && parent.team == child.team {
                Ok(())
            } else {
                Err(format!("{field}: cross_team"))
            }
        }
        _ => {
            if child.level != "individual" {
                return Err(format!("{field}: cross_level"));
            }
            Ok(())
        }
    }
}

fn validate_objectives(pack: &GoalPack) -> Result<(), String> {
    if pack.objectives.len() > MAX_KEY_RESULTS {
        return Err("objectives: too_many".to_string());
    }
    let mut titles: Vec<&str> = Vec::new();
    for (index, objective) in pack.objectives.iter().enumerate() {
        let field = format!("objectives[{index}]");
        let title = objective.title.trim();
        if title.is_empty() {
            return Err(format!("{field}.title: required"));
        }
        if title.len() > MAX_TITLE {
            return Err(format!("{field}.title: too_long"));
        }
        if titles.contains(&title) {
            return Err(format!("{field}.title: duplicate"));
        }
        if objective.description.len() > MAX_DESCRIPTION {
            return Err(format!("{field}.description: too_long"));
        }
        check_level_units(objective, &field)?;
        if !matches!(
            objective.visibility.as_str(),
            "private" | "team" | "organization"
        ) {
            return Err(format!("{field}.visibility: unknown"));
        }
        validate_tags(&objective.tags, &format!("{field}.tags"))?;
        if let Some(department) = objective.department.as_deref() {
            match find_unit(pack, department) {
                Some(unit) if unit.kind == "department" => {}
                _ => return Err(format!("{field}.department_id: unit_not_found")),
            }
        }
        if let Some(team) = objective.team.as_deref() {
            match find_unit(pack, team) {
                Some(unit) if unit.kind == "team" => {}
                _ => return Err(format!("{field}.team_id: unit_not_found")),
            }
            if let Some(department) = objective.department.as_deref() {
                if !pack
                    .teams
                    .iter()
                    .any(|unit| unit.slug == team && unit.parent.as_deref() == Some(department))
                {
                    return Err(format!("{field}.team_id: unit_department"));
                }
            }
        }
        if let Some(parent) = objective.parent.as_deref() {
            let Some(parent_index) = titles.iter().position(|title| *title == parent) else {
                return Err(format!("{field}.parent: parent_after_child"));
            };
            check_alignment(&pack.objectives[parent_index], objective, &field)?;
        }
        if objective.key_results.is_empty() {
            return Err(format!("{field}.key_results: required"));
        }
        if objective.key_results.len() > MAX_KEY_RESULTS {
            return Err(format!("{field}.key_results: too_many"));
        }
        let mut key_result_titles: Vec<&str> = Vec::new();
        for (kr_index, key_result) in objective.key_results.iter().enumerate() {
            validate_key_result(key_result, &format!("{field}.key_results[{kr_index}]"))?;
            let kr_title = key_result.title.trim();
            if key_result_titles.contains(&kr_title) {
                return Err(format!("{field}.key_results[{kr_index}].title: duplicate"));
            }
            key_result_titles.push(kr_title);
        }
        titles.push(title);
    }
    for focus in Focus::all() {
        let count = pack
            .objectives
            .iter()
            .filter(|objective| objective.focus == focus)
            .count();
        if count != 1 {
            return Err(format!("focus {}: expected_one_objective", focus.label()));
        }
    }
    Ok(())
}

fn validate_template(pack: &GoalPack) -> Result<(), String> {
    let template = &pack.template;
    let name = template.name.trim();
    if name.is_empty() {
        return Err("template.name: required".to_string());
    }
    if name.len() > MAX_NAME {
        return Err("template.name: too_long".to_string());
    }
    if template.description.len() > MAX_DESCRIPTION {
        return Err("template.description: too_long".to_string());
    }
    if template.category.len() > MAX_CATEGORY {
        return Err("template.category: too_long".to_string());
    }
    if !matches!(
        template.period_kind.as_str(),
        "month" | "quarter" | "half" | "annual"
    ) {
        return Err("template.period_kind: unknown".to_string());
    }
    validate_tags(&template.tags, "template.tags")?;
    let title = template.objective_title.trim();
    if title.is_empty() || title.len() > MAX_TITLE {
        return Err("template.objective_title: invalid".to_string());
    }
    if template.objective_description.len() > MAX_DESCRIPTION {
        return Err("template.objective_description: too_long".to_string());
    }
    if template.key_results.is_empty() {
        return Err("template.key_results: required".to_string());
    }
    if template.key_results.len() > MAX_KEY_RESULTS {
        return Err("template.key_results: too_many".to_string());
    }
    for (index, key_result) in template.key_results.iter().enumerate() {
        validate_key_result(key_result, &format!("template.key_results[{index}]"))?;
    }
    Ok(())
}

/// The full contract. Called by the seed before any write, so a bad pack never
/// leaves a half-written tree behind, and by the tests as the acceptance gate.
pub(crate) fn validate_pack(pack: &GoalPack) -> Result<(), String> {
    let name = pack.name.trim();
    if name.is_empty() || name.len() > MAX_NAME {
        return Err("pack.name: invalid".to_string());
    }
    validate_units(pack)?;
    validate_objectives(pack)?;
    validate_template(pack)?;
    Ok(())
}
