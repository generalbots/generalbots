DELETE FROM rbac_api_permissions
WHERE path_pattern IN (
    '/api/vibe/policy%',
    '/api/vibe/projects/%@/limits'
);
