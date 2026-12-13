# Tenant admins receive admin authority in every public bot, enabling cross-tenant TOOL_EXEC

Reviewed source: the `gb-dev2` working snapshot. Source review only; no bot session, tool, tenant credential, or production service was executed or accessed.

## Summary

Public bots correctly allow nonmember visitors, but the scripting layer resolves the caller's admin role globally rather than in the target bot's organization. A normal administrator of tenant A therefore enters tenant B's public bot with `ROLE`/`role` set to `admin`. If that bot's `start.bas` conditionally exposes privileged tools to admins, A receives those associations and can invoke them with a type-6 `TOOL_EXEC` message. The tool then runs with B's bot configuration and capabilities.

The project explicitly distinguishes plain org admins from platform admins; this path collapses that boundary.

## Evidence

1. **Public-bot access needs no target-org membership.** `botserver/src/core/bot/manager_ops/check_bot_access.rs:35-49` loads `is_public` and `org_id`, then returns success immediately for a public bot. This is appropriate for public chat but cannot safely imply target-org admin authority.

2. **Role resolution is not target-scoped.** `botserver/src/security/user_role.rs:40-71` takes only a user UUID, loads that user's groups, and returns `admin` for any admin-named group. It has no bot/org/branch argument. The mapped-role path at `:74-108` is likewise unscoped.

3. **Plain org admins are not platform admins.** `botserver/crates/botsecurity-auth/src/platform_admin.rs:1-13` states that the global RBAC admin group also contains plain org admins, that they are not platform admins, and that they must remain tenant-confined.

4. **The global role enters the target bot's script.** `botserver/src/basic/mod.rs:39-48` resolves the role from only the user and state pool. `ScriptService::run` at `:113-115` publishes it as both `ROLE` and `role` in BASIC.

5. **Role-gated USE TOOL creates the execution grant.** `botserver/crates/botbasic_ai/src/keywords/use_tool.rs:247-296` associates the named tool with the current session after the target bot's script evaluates the role branch. The association records session/tool; the global role has already done the authorization.

6. **Type 6 executes the associated target-bot script.** `botserver/src/core/bot/pipeline/tool_exec/direct.rs:46-55` treats that association as the authority. After it succeeds, `:75-113` loads the target bot's config and runs the tool through `ScriptService`.

## Exploitation sequence

Use disposable tenants A and B, a normal admin account in A, and a public test bot in B whose startup script associates a harmless marker tool only when `role = "admin"`.

1. Authenticate as A's tenant admin; the account has no role or membership in B.
2. Connect to B's public bot with a fresh session UUID.
3. B's `start.bas` runs and resolves A's global admin role. Its `IF role = "admin"` branch executes `USE TOOL` for B's privileged tool.
4. Send a chat frame with `message_type: 6` and that tool name.
5. The association check passes and B's tool executes with B's source, configuration, and credentials. No existing session hijack, association reuse, or platform-admin account is needed.

Expected behavior is `role = "user"` for A in B's context, no privileged association, and refusal of type 6. The current resolver has no target scope with which to produce that result.

## Impact

An administrator of any one tenant can execute role-gated BASIC/tools in any public bot that relies on the documented admin-role pattern. This can expose or modify B's Drive/database content, send through B's mail/channel integrations, invoke B's privileged APIs or paid providers, and perform admin-only catalog commands. The exact impact depends on the target bot's configured tools but crosses the intended tenant boundary by design.

CVSS v4.0: `CVSS:4.0/AV:N/AC:L/AT:N/PR:L/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N` — 8.7 High (verified with `scripts/cvss4.py`).

## Remediation

Resolve roles in the target bot's org/branch context. A caller may receive tenant-admin rights only when both the role and target-org membership match; cross-tenant rights must require the explicit platform-admin predicate. Thread that scoped decision through `ScriptService`, `start.bas`, `USE TOOL`, TOOL_EXEC, and the API command catalog rather than having each consumer call the global resolver independently.

Add a two-tenant test proving admin(A) receives `user` on public bot B, cannot associate/execute B's admin tool, and cannot invoke B's admin catalog commands. Include positive controls for a real admin of B and a verified root/platform admin, plus a non-admin public visitor.
