//! #4441 — truthful internal vacancies: validate the fields the HR screen
//! saves and keep vacancy state distinct from any public posting.

pub const VACANCY_DEPARTMENTS: [&str; 6] = [
    "engineering",
    "sales",
    "marketing",
    "hr",
    "finance",
    "operations",
];

fn clean_text(
    raw: Option<&str>,
    max_chars: usize,
    empty: &'static str,
    too_long: &'static str,
) -> Result<String, &'static str> {
    let text = raw.unwrap_or("").trim();
    if text.is_empty() {
        return Err(empty);
    }
    if text.chars().count() > max_chars {
        return Err(too_long);
    }
    Ok(text.to_string())
}

pub fn clean_position(raw: Option<&str>) -> Result<String, &'static str> {
    clean_text(raw, 200, "A vacancy title is required.", "The vacancy title is too long.")
}

pub fn clean_department(raw: Option<&str>) -> Result<String, &'static str> {
    let text = clean_text(
        raw,
        100,
        "Choose a department for this internal vacancy.",
        "The department name is too long.",
    )?;
    if !VACANCY_DEPARTMENTS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(&text))
    {
        return Err("The selected department is not available for internal vacancies.");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vacancy_title_is_required_and_bounded() {
        assert!(clean_position(None).is_err());
        assert!(clean_position(Some("   ")).is_err());
        assert_eq!(
            clean_position(Some(" Backend Engineer ")),
            Ok("Backend Engineer".to_string())
        );
        let long = "x".repeat(201);
        assert!(clean_position(Some(&long)).is_err());
    }

    #[test]
    fn vacancy_department_must_be_a_known_department() {
        assert!(clean_department(None).is_err());
        assert!(clean_department(Some("")).is_err());
        assert_eq!(
            clean_department(Some("engineering")),
            Ok("engineering".to_string())
        );
        assert_eq!(
            clean_department(Some(" Engineering ")),
            Ok("Engineering".to_string())
        );
        assert!(clean_department(Some("unknown")).is_err());
    }
}
