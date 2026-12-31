//! An absent branch is never evidence of platform administration.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum ListScope<T> {
    Platform,
    Branch(T),
    Denied,
}

pub(super) fn resolve<T>(admin: bool, branch: Option<T>) -> ListScope<T> {
    match (admin, branch) {
        (true, _) => ListScope::Platform,
        (false, Some(id)) => ListScope::Branch(id),
        (false, None) => ListScope::Denied,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_require_their_own_branch() {
        assert_eq!(resolve(false, Some(42)), ListScope::Branch(42));
        assert_eq!(resolve::<u8>(false, None), ListScope::Denied);
    }

    #[test]
    fn only_verified_admins_can_list_every_organization() {
        assert_eq!(resolve(true, Some(42)), ListScope::Platform);
        assert_eq!(resolve::<u8>(true, None), ListScope::Platform);
    }
}
