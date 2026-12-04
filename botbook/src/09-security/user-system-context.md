# User Context vs System Context 🟡 BETA

This chapter explains the two execution contexts in General Bots: User Context and System Context. Understanding these contexts is essential for building secure, properly scoped bot interactions.

## Overview

Every API call and BASIC script execution happens in one of two contexts:

| Context | Identity | Use Case |
|---------|----------|----------|
| **User Context** | The authenticated principal resolved from the session token | Interactive operations on that user's behalf |
| **System Context** | The bot itself | Work the bot starts: schedules, event handlers, AutoTask |

There is no separate bot service account and no per-context permission set in
the server. The difference is the identity a request or script carries: a
session token for user context, the bot's own configuration for system context.

## User Context

### Definition

User Context means the operation is performed **as** the authenticated user, using their identity and permissions.

### Characteristics

- **Identity**: the verified user id attached to the session
- **Permissions**: the role resolved from the user's RBAC groups (see
  [Complete Permissions Reference](./permissions-reference.md))
- **Scope**: the user's own resources and anything shared with them
- **Token**: the session token, sent as `Authorization: Bearer`, the session
  cookie or a `?token=` parameter and verified by the auth middleware

### When User Context Applies

1. **Interactive Chat**: User sends a message
2. **File Operations**: User uploads/downloads files
3. **Email Access**: User reads their inbox
4. **Calendar**: User views their schedule
5. **Tasks**: User manages their task list

### Example Flow

```
User logs in → session token issued → User asks bot to send email
                                              ↓
                              Bot delivers through its configured SMTP account
                                              ↓
                              Email "From:" shows the bot's mailbox
```

`SEND MAIL` resolves the mail account with
`smtp_config::configured_for_bot(user.bot_id)`, so the sender is the bot's
configured mailbox, not the signed-in user's address
(`botbasic_comms/src/keywords/send_mail/execute_send_mail.rs:120-145`).

### BASIC Script Example

```basic
' This runs in User Context when triggered by user interaction
' The mail is delivered through the bot's configured SMTP account

TALK "Who should I email?"
recipient = HEAR

TALK "What's the subject?"
subject = HEAR

TALK "What's the message?"
body = HEAR

SEND MAIL recipient, subject, body
TALK "Email sent to " + recipient
```

### Access Boundaries

In User Context, the bot can only access:

| Resource | Access Level |
|----------|--------------|
| Files | User's files and shared files |
| Email | User's mailbox only |
| Calendar | User's calendar only |
| Tasks | User's tasks only |
| Contacts | User's contacts |
| Meet | Meetings user is invited to |

## System Context

### Definition

System Context means the work is started by the bot rather than by a user
request: a schedule fires, an event handler runs, AutoTask executes a plan.
It runs inside the bot's process with the bot's own Vault-backed credentials.

### Characteristics

- **Identity**: the bot
- **Permissions**: whatever the bot's configured credentials allow; there is no
  separate permission grant to administer
- **Scope**: the bot's workspace and the integrations configured for it
- **Token**: none presented by a user — the bot uses its own configuration

### When System Context Applies

1. **Scheduled Tasks**: cron-based script execution via SET SCHEDULE
2. **Event Handlers**: ON keyword triggers
3. **AutoTask plans**: steps the bot executes on its own
4. **Bot-Initiated Messages**: proactive notifications

### Example Flow

```
Schedule triggers at 9:00 AM → System context activated
                                       ↓
                            Bot sends summary to all managers
                                       ↓
                            Email "From:" shows the bot's configured mailbox
```

### BASIC Script Example

```basic
' This runs in System Context (scheduled task)
' The bot sends emails from its own account

SET SCHEDULE "0 9 * * 1"  ' Every Monday at 9 AM

' Bot processes data and sends notifications
summary = LLM "Generate weekly summary"
SEND MAIL "team@example.com", "Weekly Summary", summary

PRINT "Weekly summary sent"
```

### Access Boundaries

In System Context, the bot works with:

| Resource | Access Level |
|----------|--------------|
| Files | the bot's own workspace tree |
| Email | send from the bot's configured mailbox |
| LLM | the provider configured for the bot |
| Config | the bot's own configuration files |

## Determining Context

### Automatic Detection

General Bots automatically determines context based on how the script is triggered:

| Trigger | Context |
|---------|---------|
| User sends message | User Context |
| SET SCHEDULE execution | System Context |
| ON event handler | System Context |
| HTTP API with user token | User Context |
| Internal service call | System Context |

### Context in Scripts

The context is determined by the trigger, not by keywords in the script:

```basic
' User-triggered script (User Context)
' - Runs when user interacts
' - Uses user's permissions

name = HEAR "What's your name?"
TALK "Hello, " + name
```

```basic
' Scheduled script (System Context)
' - Runs on schedule
' - Uses bot's permissions

SET SCHEDULE "0 8 * * *"  ' Daily at 8 AM
TALK "Good morning! Here's your daily briefing."
```

## Security Implications

### User Context Security

| Benefit | Consideration |
|---------|---------------|
| Limited blast radius | Cannot access others' data |
| Audit trail to user | User responsible for actions |
| Respects user permissions | May limit bot functionality |

### System Context Security

| Benefit | Consideration |
|---------|---------------|
| Full bot capabilities | limited to the bot's configured credentials |
| Cross-user operations | only what the script explicitly names |
| Scheduled automation | runs unattended, so review it as code |

## Configuration

### There is no per-context permission setting

The server has no `system-context-permissions` key and no `system-allow-*`
switches: those names occur nowhere in the code base. What a script can do is
decided by:

1. **Which user the session belongs to** — the auth middleware resolves the
   principal, and the RBAC tables map their groups to a role
   ([Complete Permissions Reference](./permissions-reference.md)).
2. **Which credentials the bot has** — SMTP, LLM and Drive credentials live in
   Vault under the bot's path; a scheduled script can only use what is
   configured there.
3. **Which keywords the bot may run** — the keyword registry and the tool
   associations of the session decide what a script can call.

A scheduled task therefore cannot escalate beyond the bot's own configuration,
and an interactive task cannot reach past the caller's permissions. There is no
service account to grant permissions to in Zitadel.

## Audit Logging

Security decisions are written to a hash-chained audit trail; ordinary
successful operations are not. A record carries the actor, the event type, the
outcome, a static action and reason code, and a SHA-256 fingerprint of the
payload — never the payload itself
(`botsecurity-core/src/audit/security_decision.rs:1-95`):

```json
{
  "event_type": "PermissionDenied",
  "actor": { "user_id": "a1b2c3d4-0000-0000-0000-000000000000" },
  "outcome": "failure",
  "description": "rbac_denied",
  "metadata": {
    "reason_code": "missing_role",
    "payload_sha256": "9f2c1b4e…"
  }
}
```

Failures and partial outcomes are always recorded; successes only for
authentication, role/group and admin changes. `SEND MAIL` returning "success" is
not an audit event.

## Best Practices

### Use User Context When

- User initiates the action
- Operation affects only the user
- Audit trail should point to user
- Respecting user permissions is required

### Use System Context When

- Scheduled or automated tasks
- Cross-user operations needed
- Bot needs elevated permissions
- System-wide actions required

### Security Guidelines

1. **Prefer user context**: schedule only what does not need a person present
2. **Keep credentials minimal**: the bot's Vault entries are its whole authority
3. **Rotate credentials**: rotate SMTP, LLM and Drive secrets in Vault
4. **Review scheduled scripts**: a schedule runs unattended, so review it as code

## Troubleshooting

### "Permission Denied" Errors

Check if the operation is running in the expected context:

- **User-triggered actions** run in User Context with user permissions
- **Scheduled actions** run in System Context with bot permissions

If a scheduled task fails with permission errors, check, in order:

1. the bot's Vault entries for the integration it calls (SMTP, LLM, Drive);
2. whether the keyword is registered for this build of the server;
3. the bot's Drive workspace, since a missing bucket reads as an empty folder
   and an empty folder reads as "file not found".

Nothing in Zitadel grants a bot permissions; the identity provider authenticates
people, not scheduled work.

### Unexpected "From" Address in Emails

The sender is the bot's configured mailbox in both contexts: `SEND MAIL` uses
`smtp_config::configured_for_bot`, not a per-user account. If the From address
is wrong, fix the bot's SMTP configuration; the trigger does not change it.

## See Also

- [Complete Permissions Reference](./permissions-reference.md) - Full permission reference
- [Bot Authentication](./bot-auth.md) - Service account setup
- [Security Policy](./security-policy-admin.md) - Security guidelines
- [SET SCHEDULE](../04-basic-scripting/keyword-set-schedule.md) - Scheduled execution