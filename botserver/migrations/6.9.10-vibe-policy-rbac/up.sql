-- #3246 — the Vibe policy and per-project limits routes were added without a
-- row in the default-deny matrix, so even an org admin got
-- 403 "No matching route permission found" before the handler ran.
-- The handlers still enforce their own roles (require_admin for the branch
-- policy, viewer/developer for a project's limits); these rows only stop the
-- gate from refusing every caller.
INSERT INTO rbac_api_permissions (method, path_pattern, group_name) VALUES
    ('GET', '/api/vibe/policy%',            'admin'),
    ('PUT', '/api/vibe/policy%',            'admin'),
    ('GET', '/api/vibe/projects/%@/limits', 'user'),
    ('PUT', '/api/vibe/projects/%@/limits', 'user')
ON CONFLICT DO NOTHING;
