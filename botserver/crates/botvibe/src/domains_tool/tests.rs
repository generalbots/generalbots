    use super::*;

    /// Two-role resolver: only `admin` holds Admin on the project, everybody
    /// else is a Viewer (#2751 acceptance: non-admin rejected, admin works).
    fn two_role_resolver(admin: Uuid) -> impl Fn(Uuid, Uuid) -> Result<ProjectRole, String> + Copy {
        move |user, _project| {
            if user == admin {
                Ok(ProjectRole::Admin)
            } else {
                Ok(ProjectRole::Viewer)
            }
        }
    }

    #[test]
    fn domain_admin_tool_rejects_non_admin() {
        let project = Uuid::new_v4();
        let admin = Uuid::new_v4();
        let viewer = Uuid::new_v4();
        let resolve = two_role_resolver(admin);

        let admin_args = serde_json::json!({ "on_behalf_of_user": admin.to_string() });
        assert_eq!(
            require_domain_admin(&admin_args, project, resolve).ok(),
            Some(admin)
        );

        let viewer_args = serde_json::json!({ "on_behalf_of_user": viewer.to_string() });
        let error = require_domain_admin(&viewer_args, project, resolve).unwrap_err();
        assert!(error.contains("forbidden"), "{error}");
        assert!(error.contains("admin"), "{error}");
    }

    #[test]
    fn domain_admin_tool_refuses_missing_or_anonymous_actor() {
        let project = Uuid::new_v4();
        let admin = Uuid::new_v4();
        let resolve = two_role_resolver(admin);
        for args in [
            serde_json::json!({}),
            serde_json::json!({ "on_behalf_of_user": Uuid::nil().to_string() }),
            serde_json::json!({ "on_behalf_of_user": "not-a-uuid" }),
        ] {
            assert!(require_domain_admin(&args, project, resolve).is_err());
        }
    }

    #[test]
    fn hostile_domain_targets_are_rejected() {
        for hostile in [
            "localhost",
            "foo.localhost",
            "127.0.0.1",
            "169.254.169.254",
            "metadata.google.internal",
            "instance-data",
            "service.internal",
            "10.0.0.5",
            "192.168.1.10",
            "[::1]",
            "shop.example.com:5432",
            "https://example.com",
            "user:pass@example.com",
            "example.com/path",
            "bad domain.example.com",
        ] {
            assert!(
                validate_tool_domain(hostile).is_err(),
                "{hostile} should be rejected"
            );
        }
        for safe in [
            "shop.example.com",
            "app.example.co.uk",
            "GB-Shop.Example.COM",
        ] {
            assert!(
                validate_tool_domain(safe).is_ok(),
                "{safe} should be accepted"
            );
        }
    }
