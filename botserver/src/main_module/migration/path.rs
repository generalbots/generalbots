//! Path safety and bounded strings for everything a bundle declares.
//!
//! A bundle is data written by another product, so nothing it declares is used
//! as a path, a column value or a store key before it passes these checks. The
//! helpers are pure and shared by the parser and the item readers, so there is
//! exactly one definition of "safe" in the importer.

use super::bundle::MAX_PATH;

/// A path inside the bundle: relative, bounded, and free of `..`, absolute
/// prefixes, backslashes and control characters.
pub fn is_safe_path(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_PATH {
        return false;
    }
    if value.contains('\\') || value.contains('\0') {
        return false;
    }
    if value.starts_with('/') || value.starts_with("./") {
        return false;
    }
    if value.chars().any(|character| character.is_control()) {
        return false;
    }
    value.split('/').all(|segment| {
        !segment.is_empty() && segment != "." && segment != ".." && is_safe_segment(segment)
    })
}

/// A single path segment: one component, bounded, no traversal.
pub fn is_safe_segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_PATH
        && !value.contains('/')
        && !value.contains('\\')
        && !value.contains('\0')
        && value != "."
        && value != ".."
        && value.chars().all(|character| !character.is_control())
}

/// Bounded copy: a declared string can never exceed the column or key it lands
/// in, so a hostile bundle cannot overflow the report either.
pub fn clipped(value: &str, max: usize) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if out.len() >= max {
            break;
        }
        out.push(character);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_path_inside_the_bundle_is_accepted() {
        assert!(is_safe_path("reports/q1.txt"));
        assert!(is_safe_path("a/b/c.txt"));
    }

    #[test]
    fn a_traversal_or_absolute_path_is_refused() {
        assert!(!is_safe_path("../../etc/passwd"));
        assert!(!is_safe_path("/etc/passwd"));
        assert!(!is_safe_path("a//b"));
        assert!(!is_safe_path("a/./b"));
        assert!(!is_safe_path("a\\b"));
        assert!(!is_safe_path(""));
    }

    #[test]
    fn a_bounded_copy_never_exceeds_its_budget() {
        assert_eq!(clipped("abcdef", 3), "abc");
        assert_eq!(clipped("ab", 3), "ab");
        assert_eq!(clipped(&"é".repeat(10), 5), "ééé");
    }
}
