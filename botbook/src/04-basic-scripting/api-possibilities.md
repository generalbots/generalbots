# API Possibilities 🟡 BETA

A bot reaches external systems through two code paths: HTTP keywords written
directly in a tool, and the integration catalog, where a provider adapter does
the protocol work. Neither path promises a specific vendor; the catalog and the
adapter registry are the authority for what a deployment can actually call.

## Calling an HTTP API from a tool

`GET`, `POST`, `PUT`, `PATCH` and `DELETE HTTP` are registered keywords, and
`SET HEADER` prepares the request:

```basic
SET HEADER "Authorization" AS "Bearer " + token
SET HEADER "Content-Type" AS "application/json"

orders = GET api_base + "/orders?status=open"
IF orders.error THEN
    RETURN {"success": false, "error": orders.error}
END IF
RETURN {"success": true, "data": orders.data}
```

Rules that come from the security model:

- **Credentials stay out of the script.** A provider credential belongs to the
  Integrations app and its Vault path; the tool reads the resolved value.
- **The request target must be a registered route or a URL the script builds
  and the sandbox allows.** Raw REST is not a chat surface; chat reaches APIs
  through catalog commands.
- **Pagination is explicit.** Loop with a bounded `WHILE` and stop on a short
  page, because the sandbox caps iterations.

`GRAPHQL` and `SOAP` exist for those protocols, and `WAIT <seconds>` gives a
retry loop a backoff.

## The integration catalog

Provider inventory comes from two halves that the connector reference is
generated from:

| Half | Location |
|---|---|
| Seeds (what is offered) | `botserver/src/apps/integration_catalog/` — auth profile, credential fields, actions, priority |
| Adapters (what works) | `botserver/crates/botintegrations/src/providers/` |

A seed carries no status field. The badge a reader sees is derived from the
adapter registry, so a provider cannot advertise an action the code does not
implement. Credential fields are declared per provider, resolved Vault-first,
and never stored in `config.csv`.

## Using the catalog in a conversation

Activate a provider's account in the Integrations app, then let the model call
the catalog commands. Do not write a separate BASIC wrapper for an endpoint that
already has an adapter, and do not document a vendor as supported because it
appears in a category list — check the generated connector page for its status
and actions.

## Where to read next

- [Integrations and connectors](/standard/en/09-automate/connectors-webhooks.html) — the generated catalog
- [Integration catalog and Office platform](/dev/en/06-apps-ui/integration-catalog-office.html) — seeds versus adapters
- [Tools, MCP, and model providers](/dev/en/04-assistant-ai/tools-mcp-models.html) — writing the tool that calls the API
