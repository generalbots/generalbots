//! Revision-bound body paragraph operations shared by Docs and the preview worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    InsertAt(usize),
    Remove(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Refusal {
    Missing = -1,
    Ambiguous = -2,
    Protected = -3,
    Stale = -4,
    Invalid = -5,
}

/// Rows carry a Word paragraph ID and the full-source eligibility result.
/// Flag 2 retains ambiguity even when a client loads only one occurrence.
pub fn plan_body_edit(
    rows: &[(u32, u8)],
    revision: &str,
    operation: &str,
) -> Result<Plan, Refusal> {
    let mut parts = operation.split(':');
    let kind = parts.next().ok_or(Refusal::Invalid)?;
    if revision.is_empty() || parts.next() != Some(revision) {
        return Err(Refusal::Stale);
    }
    let wanted = u32::from_str_radix(parts.next().ok_or(Refusal::Missing)?, 16)
        .map_err(|_| Refusal::Invalid)?;
    if wanted == 0 || wanted > i32::MAX as u32 || parts.next().is_some() {
        return Err(Refusal::Invalid);
    }
    let mut hits = rows.iter().enumerate().filter(|(_, row)| row.0 == wanted);
    let (index, row) = hits.next().ok_or(Refusal::Missing)?;
    if hits.next().is_some() || row.1 == 2 {
        return Err(Refusal::Ambiguous);
    }
    if row.1 != 0 {
        return Err(Refusal::Protected);
    }
    match kind {
        "insert" => Ok(Plan::InsertAt(index + 1)),
        "delete" => Ok(Plan::Remove(wanted)),
        _ => Err(Refusal::Invalid),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_identity() {
        let mut rows = [(10, 0), (20, 0), (30, 0), (40, 0)];
        let plan = |items: &[(u32, u8)]| plan_body_edit(items, "rev", "insert:rev:1e");
        assert_eq!(plan(&rows), Ok(Plan::InsertAt(3)));
        assert_eq!(
            plan_body_edit(&rows, "rev", "delete:rev:14"),
            Ok(Plan::Remove(20))
        );
        assert_eq!(
            plan_body_edit(&rows, "new", "delete:rev:14"),
            Err(Refusal::Stale)
        );
        assert_eq!(plan(&rows[..2]), Err(Refusal::Missing));
        rows[2].1 = 1;
        assert_eq!(plan(&rows), Err(Refusal::Protected));
        rows[3].0 = 30;
        assert_eq!(plan(&rows), Err(Refusal::Ambiguous));
    }
}
