//! Administrator-only database routes (#3171).
//!
//! The generic SQL runner and the schema-shaping endpoints execute arbitrary
//! SQL/DDL against the workspace database with the platform credentials. They
//! are listed in the admin table (not in `routes_user`) so a non-administrator
//! is refused by the middleware *before* the handler; the handler enforces the
//! same administrator role against the verified JWT, so both layers agree.
//!
//! The grid/schema reads and the parameterized single-row edits stay in the
//! authenticated table: they are tenant-scoped and the Vibe database pane edits
//! project rows as a non-admin owner.

use super::*;

fn admin_roles() -> Vec<String> {
    vec!["Admin".to_string(), "SuperAdmin".to_string()]
}

/// The SQL-execution and schema-DDL database endpoints.
pub(crate) fn database_routes() -> Vec<RoutePermission> {
    vec![
        RoutePermission::new("/api/database/fixture", "POST", "").with_roles(admin_roles()),
        RoutePermission::new("/api/database/saved-queries", "POST", "").with_roles(admin_roles()),
        RoutePermission::new("/api/database/saved-queries/{id}", "PUT", "").with_roles(admin_roles()),
        RoutePermission::new("/api/database/saved-queries/{id}", "DELETE", "").with_roles(admin_roles()),
        // POST /api/database/query — the generic SQL runner (reads + the
        // intentional, separately admin-gated DML path).
        RoutePermission::new("/api/database/query", "POST", "").with_roles(admin_roles()),
        // POST /api/database/table — CREATE TABLE.
        RoutePermission::new("/api/database/table", "POST", "").with_roles(admin_roles()),
        // PUT /api/database/table/{name} — ALTER TABLE (rename/columns).
        RoutePermission::new("/api/database/table/{name}", "PUT", "").with_roles(admin_roles()),
        // DELETE /api/database/table/{name} — DROP TABLE.
        RoutePermission::new("/api/database/table/{name}", "DELETE", "").with_roles(admin_roles()),
        // POST /api/database/table/{name}/column — ALTER TABLE ADD COLUMN.
        RoutePermission::new("/api/database/table/{name}/column", "POST", "")
            .with_roles(admin_roles()),
        // POST /api/database/table/{name}/rows/batch-delete — bulk row delete.
        RoutePermission::new("/api/database/table/{name}/rows/batch-delete", "POST", "")
            .with_roles(admin_roles()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_database_admin_route_requires_an_admin_role() {
        let routes = database_routes();
        assert!(!routes.is_empty());
        for route in &routes {
            assert!(
                route.required_roles.iter().any(|role| role == "Admin"),
                "{} {} must require Admin",
                route.method,
                route.path_pattern
            );
            assert!(
                route.required_roles.iter().any(|role| role == "SuperAdmin"),
                "{} {} must also allow SuperAdmin",
                route.method,
                route.path_pattern
            );
            assert!(
                route.required_permission.is_empty(),
                "{} {} must be gated by role, not by permission string",
                route.method,
                route.path_pattern
            );
        }
    }

    #[test]
    fn the_sql_runner_is_admin_only_but_the_grid_is_not_in_this_table() {
        let routes = database_routes();
        let query = routes
            .iter()
            .find(|route| route.path_pattern == "/api/database/query")
            .expect("the SQL runner must be registered");
        assert_eq!(query.method, "POST");
        assert!(query.matches_path("/api/database/query"));
        assert!(!query.matches_path("/api/database/query/extra"));

        for (verb, path) in [
            ("POST", "/api/database/fixture"),
            ("POST", "/api/database/saved-queries"),
            ("PUT", "/api/database/saved-queries/123"),
            ("DELETE", "/api/database/saved-queries/123"),
        ] {
            assert!(routes.iter().any(|route| route.method == verb && route.matches_path(path)));
        }

        // Grid/data and single-row edits stay in the authenticated table.
        for (method, path) in [
            ("GET", "/api/database/schema"),
            ("GET", "/api/database/table/users/data"),
            ("POST", "/api/database/table/users/row"),
            ("PUT", "/api/database/table/users/row/1"),
            ("DELETE", "/api/database/table/users/row/1"),
        ] {
            assert!(
                !routes
                    .iter()
                    .any(|route| route.method == method && route.matches_path(path)),
                "{method} {path} must stay a user route"
            );
        }
    }
}
