# Settings

Settings manages personal preferences, account connections, memory, app
permissions, organization access and system options. The visible sections and
administrative controls depend on the signed-in user's permissions.

## Profile and appearance

The account preference API stores the display name, locale, theme, wallpaper,
date and time formats, and first day of the week for the signed-in user.
Changing a preference saves it to that account. Reload Settings to confirm the
saved value was returned by the server. A load or save error is announced in
the preference status region; a failed save must not be treated as complete.

## Memory and AI accounts

Memory preferences and notes are shown for the current account and workspace
context. AI account entries report connection state without exposing provider
credentials. An expired or unavailable account is not a connected account.
An expired account can be disconnected without reconnecting it. After a successful disconnect, the provider shows Not connected.
Use the account's connection flow to change its state, then reload to verify.

## Users, groups and system settings

Administrative sections are shown only after the signed-in identity is
resolved. Administrators can manage users and groups and review system
settings. A non-administrator should not see or be able to use those controls;
the server remains responsible for authorization. App permissions list grants
for the current user and allow revocation. Revocation reports success only
after the server confirms a removed grant.

## Sample fixture and data scope

Settings owns a deterministic fixture entry point in
`botserver/crates/botsettings/src/sample_fixture.rs`. It accepts only the
dedicated sample organization, branch, bot, administrator and member IDs, and
checks membership before assigning roles. The fixture
provides personal preferences, sample-prefixed RBAC roles/groups/permissions,
an expired AI account state without credentials, one app permission grant,
and one sample memory note. RBAC rows use deterministic IDs and do not reuse
another row merely because its name matches. Re-running the fixture does not
duplicate its rows.

The fixture does not create provider credentials, contact real services, send
messages, make payments, start a VM or call a paid model. Its data is sample
tenant data and must not be interpreted as a live provider connection. The
primary sample account is required. A secondary sample member receives RBAC
assignments only if that user already exists and belongs to the sample
organization. The fixture never creates a user. Fixture writes commit as one
transaction and roll back together on a collision or write failure. The sample
initializer runs it after the common seed in opted-in development builds.
