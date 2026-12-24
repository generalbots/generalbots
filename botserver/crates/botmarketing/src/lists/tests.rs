    use super::in_branch_scope;
    use uuid::Uuid;

    #[test]
    fn scoped_predicate_accepts_own_branch() {
        let branch = Uuid::new_v4();
        assert!(in_branch_scope(branch, branch));
    }

    #[test]
    fn scoped_predicate_rejects_foreign_branch() {
        let tenant_a = Uuid::new_v4();
        let tenant_b = Uuid::new_v4();
        assert_ne!(tenant_a, tenant_b);
        assert!(!in_branch_scope(tenant_b, tenant_a));
        assert!(!in_branch_scope(tenant_a, tenant_b));
    }

    #[test]
    fn scoped_predicate_never_matches_a_different_tenant_even_when_one_is_nil() {
        let real = Uuid::new_v4();
        assert!(!in_branch_scope(real, Uuid::nil()));
        assert!(!in_branch_scope(Uuid::nil(), real));
        assert!(in_branch_scope(Uuid::nil(), Uuid::nil()));
    }
