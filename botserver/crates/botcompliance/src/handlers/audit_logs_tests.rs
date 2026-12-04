    use super::*;
    use botsecurity_auth::Role;

    #[test]
    fn administrators_and_internal_principals_may_append_audit_events() {
        let admin =
            AuthenticatedUser::new(Uuid::new_v4(), "admin".to_string()).with_role(Role::Admin);
        let super_admin =
            AuthenticatedUser::new(Uuid::new_v4(), "root".to_string()).with_role(Role::SuperAdmin);
        let service = AuthenticatedUser::service("internal");
        let bot = AuthenticatedUser::bot_user(Uuid::new_v4(), "worker");

        assert!(may_create_audit_log(&admin));
        assert!(may_create_audit_log(&super_admin));
        assert!(may_create_audit_log(&service));
        assert!(may_create_audit_log(&bot));
    }

    #[test]
    fn ordinary_and_anonymous_users_cannot_append_audit_events() {
        let regular = AuthenticatedUser::new(Uuid::new_v4(), "alice".to_string());
        let moderator =
            AuthenticatedUser::new(Uuid::new_v4(), "mod".to_string()).with_role(Role::Moderator);
        let anonymous = AuthenticatedUser::anonymous();

        assert!(!may_create_audit_log(&regular));
        assert!(!may_create_audit_log(&moderator));
        assert!(!may_create_audit_log(&anonymous));
    }

    #[test]
    fn actor_is_always_the_authenticated_principal_id() {
        let user_id = Uuid::new_v4();
        let user = AuthenticatedUser::new(user_id, "admin".to_string()).with_role(Role::Admin);

        assert_eq!(audit_actor_id(&user), user_id);
        assert_eq!(audit_actor_id(&AuthenticatedUser::anonymous()), Uuid::nil());
    }

    #[test]
    fn non_admin_cannot_widen_scope_with_all_tenants_flag() {
        let org = Uuid::new_v4();
        let branch = Uuid::new_v4();
        let regular = AuthenticatedUser::new(Uuid::new_v4(), "alice".to_string());
        let moderator =
            AuthenticatedUser::new(Uuid::new_v4(), "mod".to_string()).with_role(Role::Moderator);

        for user in [&regular, &moderator] {
            let scope = audit_log_scope(user.is_admin(), true, Some(org), branch);
            assert_eq!((scope.branch_id, scope.org_id), (Some(branch), Some(org)));
        }

        // No org claim still leaves the verified branch as a hard boundary.
        let scope = audit_log_scope(regular.is_admin(), true, None, branch);
        assert_eq!((scope.branch_id, scope.org_id), (Some(branch), None));
    }

    #[test]
    fn admin_is_tenant_scoped_unless_broad_scope_is_explicit() {
        let org = Uuid::new_v4();
        let branch = Uuid::new_v4();
        let admin =
            AuthenticatedUser::new(Uuid::new_v4(), "admin".to_string()).with_role(Role::Admin);

        let scoped = audit_log_scope(admin.is_admin(), false, Some(org), branch);
        assert_eq!((scoped.branch_id, scoped.org_id), (Some(branch), Some(org)));

        let super_admin =
            AuthenticatedUser::new(Uuid::new_v4(), "root".to_string()).with_role(Role::SuperAdmin);
        let broad = audit_log_scope(super_admin.is_admin(), true, Some(org), branch);
        assert_eq!((broad.branch_id, broad.org_id), (None, None));
    }

    #[test]
    fn page_size_is_capped_and_always_positive() {
        assert_eq!(audit_log_limit(None), DEFAULT_AUDIT_LOG_LIMIT);
        assert_eq!(audit_log_limit(Some(i64::MAX)), MAX_AUDIT_LOG_LIMIT);
        assert_eq!(audit_log_limit(Some(0)), 1);
        assert_eq!(audit_log_limit(Some(-25)), 1);
        assert_eq!(audit_log_limit(Some(50)), 50);
    }
