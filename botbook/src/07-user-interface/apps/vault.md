# Vault

Vault lists team credential metadata while keeping secret values in Vault KV.
Reveal and rotation require a short-lived password step-up grant, and reveal,
rotation, sharing and revocation write audit events. Metadata remains visible
according to the item ACL; denied actions fail with a localized error and never
fall back to environment variables or database-stored secret values.

## Use Vault

Use the search field and category, status and environment filters to find
credential metadata. Open a row to review its details. A failed list request
shows an error instead of claiming the Vault is empty; use **Refresh** after
sign-in or access changes.

Choose **Reveal** only when you need a stored value. Enter the account password
for step-up confirmation, then verify the corresponding event in that item's
**Audit trail** or the account's **Audit log**. Revealed values hide
automatically after 30 seconds; **Hide values now** masks them sooner.

Owners can share access, revoke a share, or rotate a secret from the item's
actions. Rotation requires step-up confirmation and a new secret value. After
each change, reload the item and check the audit history. A denied action or
failed request must be resolved before treating the change as complete.

## Sample data and scope

The dedicated sample tenant is seeded on startup with five deterministic
credential metadata rows, two shares and idempotent audit history. The fixture
is organization- and branch-scoped; rerunning the seed does not duplicate
items, shares or events. The reveal target's synthetic password is written only
to Vault KV by the explicit admin fixture endpoint when Vault is healthy. It is
never stored in PostgreSQL, source code, documentation or logs.

The branch sample-data inventory keeps Vault blocked because secrets are never
part of a general branch pack. The dedicated sample-tenant fixture is the only
safe demo path for Vault and contains no real PII, outbound calls, payments or
paid model calls.
