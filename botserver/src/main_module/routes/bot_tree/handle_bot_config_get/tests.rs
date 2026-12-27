    use super::*;

    fn org(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn scope_grants_platform_admin_and_public_bots() {
        let foreign = org(99);
        // A platform admin may read any bot, even a foreign private one.
        assert!(bot_config_in_scope(false, foreign, &[], true));
        // A public bot is readable by authenticated non-admins.
        assert!(bot_config_in_scope(true, foreign, &[], false));
    }

    #[test]
    fn two_tenant_isolation() {
        let tenant_a = org(1);
        let tenant_b = org(2);
        let caller_a_orgs = [tenant_a];

        // Caller A may read its own tenant's private bot.
        assert!(bot_config_in_scope(false, tenant_a, &caller_a_orgs, false));
        // Caller A may NOT read tenant B's private bot — must be a 404.
        assert!(!bot_config_in_scope(false, tenant_b, &caller_a_orgs, false));
        // A public bot of tenant B is visible to caller A.
        assert!(bot_config_in_scope(true, tenant_b, &caller_a_orgs, false));
        // A caller with no orgs cannot read any private bot.
        assert!(!bot_config_in_scope(false, tenant_a, &[], false));
    }
